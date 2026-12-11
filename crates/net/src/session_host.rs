use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use quinn::{Connection, Endpoint};
use tokio::sync::Notify;
use vexel_core::CoreError;
use vexel_media::capture::ScreenCapturer;
use vexel_media::input::InputInjector;
use vexel_proto::{ControlMsg, NodeIdentity, PROTOCOL_VERSION, StreamKind, identity::ct_eq_32};

use crate::framed_io::{read_frame, read_stream_kind, write_frame};
use crate::host_loops::{spawn_aux_streams, spawn_video_loop};
use crate::tls::{NodeTlsMaterial, identity_binding_payload};

/// Factory closures allowing real OS capture/input in production and synthetic mocks in tests.
pub type CapturerFactory =
    Arc<dyn Fn() -> Result<Box<dyn ScreenCapturer>, CoreError> + Send + Sync>;
pub type InjectorFactory = Arc<dyn Fn() -> Result<Box<dyn InputInjector>, CoreError> + Send + Sync>;

/// Runtime configuration for a Vexel QUIC Host listener.
#[derive(Clone)]
pub struct HostConfig {
    pub identity: NodeIdentity,
    pub display_name: String,
    pub listen_addr: SocketAddr,
    pub target_fps: u8,
    pub password_salt: Option<[u8; 16]>,
    pub password_hash: Option<[u8; 32]>,
    pub file_root: PathBuf,
    pub capturer_factory: CapturerFactory,
    pub injector_factory: InjectorFactory,
}

/// Active QUIC host server accepting authenticated zero-trust remote sessions.
pub struct HostServer {
    local_addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    notify_stop: Arc<Notify>,
}

impl HostServer {
    /// Starts the QUIC host endpoint on `config.listen_addr` using the provided Tokio handle.
    pub fn start(config: HostConfig, handle: &tokio::runtime::Handle) -> Result<Self, CoreError> {
        let tls = NodeTlsMaterial::generate()?;
        let _guard = handle.enter();
        let endpoint = Endpoint::server(tls.server_config.clone(), config.listen_addr)
            .map_err(|err| CoreError::Network(format!("host bind failed: {err}")))?;
        let local_addr = endpoint
            .local_addr()
            .map_err(|err| CoreError::Network(err.to_string()))?;

        let shutdown = Arc::new(AtomicBool::new(false));
        let notify_stop = Arc::new(Notify::new());
        let shutdown_bg = Arc::clone(&shutdown);
        let notify_bg = Arc::clone(&notify_stop);
        let tls_digest = tls.cert_digest;

        handle.spawn(async move {
            loop {
                tokio::select! {
                    () = notify_bg.notified() => break,
                    incoming = endpoint.accept() => {
                        let Some(conn_fut) = incoming else { break; };
                        if shutdown_bg.load(Ordering::Acquire) {
                            break;
                        }
                        let cfg = config.clone();
                        tokio::spawn(async move {
                            if let Ok(conn) = conn_fut.await
                                && let Err(err) = handle_connection(conn, tls_digest, cfg).await
                            {
                                tracing::warn!(%err, "host session ended with error");
                            }
                        });
                    }
                }
            }
            endpoint.close(0u32.into(), b"host shutdown");
        });

        Ok(Self {
            local_addr,
            shutdown,
            notify_stop,
        })
    }

    /// Returns the actual bound socket address.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Stops accepting new connections.
    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::Release);
        self.notify_stop.notify_waiters();
    }
}

impl Drop for HostServer {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn handle_connection(
    conn: Connection,
    tls_cert_digest: [u8; 32],
    cfg: HostConfig,
) -> Result<(), CoreError> {
    let (mut ctrl_send, mut ctrl_recv) = conn
        .accept_bi()
        .await
        .map_err(|err| CoreError::Network(err.to_string()))?;
    if read_stream_kind(&mut ctrl_recv).await? != StreamKind::Control {
        return Err(CoreError::Network(
            "expected control stream first".to_owned(),
        ));
    }

    let mut nonce = [0u8; 16];
    getrandom::getrandom(&mut nonce).map_err(|err| CoreError::Network(err.to_string()))?;
    let payload = identity_binding_payload(PROTOCOL_VERSION, &tls_cert_digest, &nonce);
    let hello = ControlMsg::Hello {
        protocol_version: PROTOCOL_VERSION,
        identity: cfg.identity.public_identity(),
        display_name: cfg.display_name.clone(),
        tls_cert_digest,
        nonce,
        signature: cfg.identity.sign(&payload),
    };
    write_frame(&mut ctrl_send, &hello).await?;

    let require_password = cfg.password_hash.is_some();
    let salt = cfg.password_salt.unwrap_or([0u8; 16]);
    write_frame(
        &mut ctrl_send,
        &ControlMsg::AuthChallenge {
            salt,
            require_password,
        },
    )
    .await?;

    let auth_ok = match read_frame::<ControlMsg>(&mut ctrl_recv).await? {
        Some(ControlMsg::AuthRequest { password_digest }) => {
            match (cfg.password_hash, password_digest) {
                (None, _) => true,
                (Some(expected), Some(got)) => ct_eq_32(&expected, &got),
                (Some(_), None) => false,
            }
        }
        _ => false,
    };

    let capturer = (cfg.capturer_factory)()?;
    let (screen_w, screen_h) = capturer.dimensions();
    let (origin_x, origin_y) = capturer.origin();

    write_frame(
        &mut ctrl_send,
        &ControlMsg::AuthResult {
            accepted: auth_ok,
            reason: (!auth_ok).then(|| "invalid access password".to_owned()),
            screen_width: screen_w,
            screen_height: screen_h,
        },
    )
    .await?;
    if !auth_ok {
        return Err(CoreError::Network("authentication failed".to_owned()));
    }

    let fps = Arc::new(AtomicU8::new(cfg.target_fps.clamp(5, 120)));
    let force_keyframe = Arc::new(AtomicBool::new(true));
    let session_alive = Arc::new(AtomicBool::new(true));

    let video_task = spawn_video_loop(
        conn.clone(),
        capturer,
        Arc::clone(&fps),
        Arc::clone(&force_keyframe),
        Arc::clone(&session_alive),
    );
    let aux_task = spawn_aux_streams(
        conn.clone(),
        &cfg.injector_factory,
        cfg.file_root.clone(),
        origin_x,
        origin_y,
        screen_w,
        screen_h,
        Arc::clone(&session_alive),
    );

    while let Some(msg) = read_frame::<ControlMsg>(&mut ctrl_recv).await? {
        match msg {
            ControlMsg::RequestKeyframe => force_keyframe.store(true, Ordering::Release),
            ControlMsg::SetTargetFps { fps: next } => {
                fps.store(next.clamp(5, 120), Ordering::Release);
            }
            ControlMsg::Ping { sent_us } => {
                write_frame(&mut ctrl_send, &ControlMsg::Pong { sent_us }).await?;
            }
            ControlMsg::Disconnect { .. } => break,
            _ => {}
        }
    }

    session_alive.store(false, Ordering::Release);
    video_task.abort();
    aux_task.abort();
    conn.close(0u32.into(), b"session ended");
    Ok(())
}
