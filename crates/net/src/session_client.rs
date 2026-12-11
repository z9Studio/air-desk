use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use quinn::Endpoint;
use tokio::sync::mpsc;
use vexel_core::{ConnectionTransport, CoreError};
use vexel_media::TileDeltaDecoder;
use vexel_proto::{ClipboardMsg, ControlMsg, FileMsg, InputMsg, PeerId, StreamKind};

use crate::client_handshake::perform_handshake;
pub use crate::client_types::{ClientEvent, ClientHandle, RemoteFrame};
use crate::framed_io::{read_frame, write_frame, write_stream_kind};
use crate::tls::build_client_config;
use crate::video_rx::spawn_video_receivers;

/// Connects to a remote Vexel host over QUIC TLS 1.3 and verifies Ed25519 identity fail-closed.
pub struct RemoteClient;

impl RemoteClient {
    /// Connects directly to `addr`, verifying `expected_peer_id` if provided.
    pub fn connect(
        addr: SocketAddr,
        expected_peer_id: Option<PeerId>,
        password: Option<String>,
        transport: ConnectionTransport,
        events_tx: async_channel::Sender<ClientEvent>,
        handle: &tokio::runtime::Handle,
    ) -> Result<ClientHandle, CoreError> {
        let (client_cfg, observed_digest) = build_client_config()?;
        let bind_addr: SocketAddr = if addr.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        }
        .parse()
        .map_err(|err| CoreError::Network(format!("bind parse error: {err}")))?;

        let _guard = handle.enter();
        let mut endpoint = Endpoint::client(bind_addr)
            .map_err(|err| CoreError::Network(format!("client endpoint failed: {err}")))?;
        endpoint.set_default_client_config(client_cfg);

        let (input_tx, input_rx) = mpsc::unbounded_channel();
        let (ctrl_tx, ctrl_rx) = mpsc::unbounded_channel();
        let (file_tx, file_rx) = mpsc::unbounded_channel();
        let (clip_tx, clip_rx) = mpsc::unbounded_channel();
        let ctrl_tx_bg = ctrl_tx.clone();

        handle.spawn(async move {
            let res = run_client(
                endpoint,
                addr,
                expected_peer_id,
                password,
                transport,
                observed_digest,
                events_tx.clone(),
                input_rx,
                ctrl_tx_bg,
                ctrl_rx,
                file_rx,
                clip_rx,
            )
            .await;
            if let Err(err) = res {
                let _ = events_tx.send(ClientEvent::Error(err.to_string())).await;
                let _ = events_tx
                    .send(ClientEvent::Disconnected(err.to_string()))
                    .await;
            }
        });

        Ok(ClientHandle {
            input: input_tx,
            ctrl: ctrl_tx,
            file: file_tx,
            clip: clip_tx,
        })
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_client(
    endpoint: Endpoint,
    addr: SocketAddr,
    expected_peer_id: Option<PeerId>,
    password: Option<String>,
    transport: ConnectionTransport,
    observed_digest: Arc<Mutex<Option<[u8; 32]>>>,
    events_tx: async_channel::Sender<ClientEvent>,
    mut input_rx: mpsc::UnboundedReceiver<InputMsg>,
    ctrl_tx: mpsc::UnboundedSender<ControlMsg>,
    mut ctrl_rx: mpsc::UnboundedReceiver<ControlMsg>,
    mut file_rx: mpsc::UnboundedReceiver<FileMsg>,
    mut clip_rx: mpsc::UnboundedReceiver<ClipboardMsg>,
) -> Result<(), CoreError> {
    let conn_fut = endpoint
        .connect(addr, "vexel.peer")
        .map_err(|err| CoreError::Network(format!("connect error: {err}")))?;
    let conn = tokio::time::timeout(Duration::from_secs(8), conn_fut)
        .await
        .map_err(|_| CoreError::Network("QUIC connection timed out (8s)".to_owned()))?
        .map_err(|err| CoreError::Network(format!("quic handshake failed: {err}")))?;

    let mut hs = perform_handshake(
        &conn,
        expected_peer_id.as_ref(),
        password.as_deref(),
        &observed_digest,
    )
    .await?;

    let _ = events_tx
        .send(ClientEvent::Connected {
            peer_id: hs.peer_id,
            display_name: hs.display_name,
            width: hs.screen_width,
            height: hs.screen_height,
            transport,
        })
        .await;

    let (mut input_send, _) = conn
        .open_bi()
        .await
        .map_err(|e| CoreError::Network(e.to_string()))?;
    write_stream_kind(&mut input_send, StreamKind::Input).await?;
    let (mut file_send, mut file_recv) = conn
        .open_bi()
        .await
        .map_err(|e| CoreError::Network(e.to_string()))?;
    write_stream_kind(&mut file_send, StreamKind::FileTransfer).await?;
    let (mut clip_send, mut clip_recv) = conn
        .open_bi()
        .await
        .map_err(|e| CoreError::Network(e.to_string()))?;
    write_stream_kind(&mut clip_send, StreamKind::Clipboard).await?;

    let decoder = Arc::new(Mutex::new(TileDeltaDecoder::new()));
    let rtt_ms = Arc::new(Mutex::new(0.0f32));
    spawn_video_receivers(&conn, &decoder, &events_tx, &ctrl_tx, &rtt_ms, transport);

    let tx_clip = events_tx.clone();
    tokio::spawn(async move {
        while let Ok(Some(msg)) = read_frame::<ClipboardMsg>(&mut clip_recv).await {
            if let ClipboardMsg::Text { text, .. } = msg {
                let _ = tx_clip.send(ClientEvent::ClipboardText(text)).await;
            }
        }
    });

    let tx_file = events_tx.clone();
    tokio::spawn(async move {
        while let Ok(Some(msg)) = read_frame::<FileMsg>(&mut file_recv).await {
            match msg {
                FileMsg::DirListing { path, entries } => {
                    let _ = tx_file
                        .send(ClientEvent::DirListing { path, entries })
                        .await;
                }
                FileMsg::Error { message } => {
                    let _ = tx_file.send(ClientEvent::Error(message)).await;
                }
                _ => {}
            }
        }
    });

    let mut ping_tick = tokio::time::interval(Duration::from_secs(1));
    let start = Instant::now();
    loop {
        tokio::select! {
            _ = ping_tick.tick() => {
                let sent_us = u64::try_from(start.elapsed().as_micros()).unwrap_or(0);
                let _ = write_frame(&mut hs.ctrl_send, &ControlMsg::Ping { sent_us }).await;
            }
            Ok(Some(msg)) = read_frame::<ControlMsg>(&mut hs.ctrl_recv) => {
                match msg {
                    ControlMsg::Pong { sent_us } => {
                        let now_us = u64::try_from(start.elapsed().as_micros()).unwrap_or(sent_us);
                        *rtt_ms.lock() = now_us.saturating_sub(sent_us) as f32 / 1000.0;
                    }
                    ControlMsg::Disconnect { reason } => {
                        let _ = events_tx.send(ClientEvent::Disconnected(reason)).await;
                        break;
                    }
                    _ => {}
                }
            }
            Some(input) = input_rx.recv() => { let _ = write_frame(&mut input_send, &input).await; }
            Some(ctrl) = ctrl_rx.recv() => {
                let disconnect = matches!(ctrl, ControlMsg::Disconnect { .. });
                let _ = write_frame(&mut hs.ctrl_send, &ctrl).await;
                if disconnect { break; }
            }
            Some(fmsg) = file_rx.recv() => { let _ = write_frame(&mut file_send, &fmsg).await; }
            Some(cmsg) = clip_rx.recv() => { let _ = write_frame(&mut clip_send, &cmsg).await; }
        }
    }

    conn.close(0u32.into(), b"bye");
    Ok(())
}
