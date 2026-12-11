use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use parking_lot::Mutex;
use quinn::{Connection, Endpoint};
use tokio::sync::Notify;
use vexel_core::CoreError;
use vexel_media::capture::ScreenCapturer;
use vexel_media::input::InputInjector;
use vexel_proto::{ControlMsg, NodeIdentity, StreamKind};

use crate::client_handshake::authenticate_host_client;
use crate::framed_io::{read_frame, read_stream_kind, write_frame};
use crate::host_loops::{spawn_audio_loop, spawn_aux_streams, spawn_video_loop};
use crate::tls::NodeTlsMaterial;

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
    pub allow_keyboard_mouse: bool,
    pub allow_clipboard: bool,
    pub allow_audio: bool,
    pub file_root: PathBuf,
    pub capturer_factory: CapturerFactory,
    pub injector_factory: InjectorFactory,
}

/// Active QUIC host server accepting authenticated zero-trust remote sessions.
pub struct HostServer {
    local_addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    notify_stop: Arc<Notify>,
    allow_keyboard_mouse: Arc<AtomicBool>,
    allow_clipboard: Arc<AtomicBool>,
    allow_audio: Arc<AtomicBool>,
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
        let allow_km = Arc::new(AtomicBool::new(config.allow_keyboard_mouse));
        let allow_clip = Arc::new(AtomicBool::new(config.allow_clipboard));
        let allow_audio = Arc::new(AtomicBool::new(config.allow_audio));
        let shutdown_bg = Arc::clone(&shutdown);
        let notify_bg = Arc::clone(&notify_stop);
        let km_bg = Arc::clone(&allow_km);
        let clip_bg = Arc::clone(&allow_clip);
        let audio_bg = Arc::clone(&allow_audio);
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
                        let km = Arc::clone(&km_bg);
                        let clip = Arc::clone(&clip_bg);
                        let audio = Arc::clone(&audio_bg);
                        tokio::spawn(async move {
                            if let Ok(conn) = conn_fut.await
                                && let Err(err) = handle_connection(conn, tls_digest, cfg, km, clip, audio).await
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
            allow_keyboard_mouse: allow_km,
            allow_clipboard: allow_clip,
            allow_audio,
        })
    }

    /// Updates live input, clipboard, and audio permissions for active and future sessions.
    pub fn set_permissions(&self, keyboard_mouse: bool, clipboard: bool, audio: bool) {
        self.allow_keyboard_mouse
            .store(keyboard_mouse, Ordering::Release);
        self.allow_clipboard.store(clipboard, Ordering::Release);
        self.allow_audio.store(audio, Ordering::Release);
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
    allow_keyboard_mouse: Arc<AtomicBool>,
    allow_clipboard: Arc<AtomicBool>,
    allow_audio: Arc<AtomicBool>,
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

    authenticate_host_client(
        &mut ctrl_send,
        &mut ctrl_recv,
        tls_cert_digest,
        &cfg.identity,
        &cfg.display_name,
        cfg.password_salt,
        cfg.password_hash,
    )
    .await?;

    let capturer = (cfg.capturer_factory)()?;
    let monitors = capturer.monitors();
    let (screen_w, screen_h) = capturer.dimensions();
    let (input_w, input_h) = capturer.logical_dimensions();
    let (origin_x, origin_y) = capturer.origin();

    write_frame(
        &mut ctrl_send,
        &ControlMsg::AuthResult {
            accepted: true,
            reason: None,
            screen_width: screen_w,
            screen_height: screen_h,
        },
    )
    .await?;
    if !monitors.is_empty() {
        write_frame(&mut ctrl_send, &ControlMsg::Monitors(monitors)).await?;
    }

    let fps = Arc::new(AtomicU8::new(cfg.target_fps.clamp(5, 120)));
    let force_keyframe = Arc::new(AtomicBool::new(true));
    let session_alive = Arc::new(AtomicBool::new(true));
    let shared_cap = Arc::new(Mutex::new(capturer));
    let input_bounds = Arc::new(Mutex::new((origin_x, origin_y, input_w, input_h)));

    let video_task = spawn_video_loop(
        conn.clone(),
        Arc::clone(&shared_cap),
        Arc::clone(&fps),
        Arc::clone(&force_keyframe),
        Arc::clone(&session_alive),
    );
    let audio_task = spawn_audio_loop(conn.clone(), allow_audio, Arc::clone(&session_alive));
    let aux_task = spawn_aux_streams(
        conn.clone(),
        &cfg.injector_factory,
        cfg.file_root.clone(),
        Arc::clone(&input_bounds),
        allow_keyboard_mouse,
        allow_clipboard,
        Arc::clone(&session_alive),
    );

    while let Some(msg) = read_frame::<ControlMsg>(&mut ctrl_recv).await? {
        match msg {
            ControlMsg::RequestKeyframe => force_keyframe.store(true, Ordering::Release),
            ControlMsg::SelectMonitor { index } => {
                let mut cap = shared_cap.lock();
                if cap.switch_monitor(index).is_ok() {
                    let (ox, oy) = cap.origin();
                    let (lw, lh) = cap.logical_dimensions();
                    *input_bounds.lock() = (ox, oy, lw, lh);
                    force_keyframe.store(true, Ordering::Release);
                }
            }
            ControlMsg::SetFps { fps: next_fps } => {
                fps.store(next_fps.clamp(5, 120), Ordering::Release);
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
    audio_task.abort();
    aux_task.abort();
    conn.close(0u32.into(), b"session ended");
    Ok(())
}
