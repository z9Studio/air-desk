use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use quinn::Connection;
use tokio::sync::mpsc;
use vexel_core::{ConnectionTransport, CoreError, SessionMetrics};
use vexel_media::{AudioPlayer, TileDeltaDecoder};
use vexel_proto::{
    AudioPacket, ControlMsg, MAX_FRAME_BYTES, StreamKind, VideoPacket, decode_message,
};

use crate::framed_io::read_stream_kind;
use crate::session_client::{ClientEvent, RemoteFrame};

/// Spawns concurrent QUIC datagram and uni-stream video + audio receivers feeding `events_tx`.
pub(crate) fn spawn_video_receivers(
    conn: &Connection,
    decoder: &Arc<Mutex<TileDeltaDecoder>>,
    events_tx: &async_channel::Sender<ClientEvent>,
    ctrl_tx: &mpsc::UnboundedSender<ControlMsg>,
    rtt_ms: &Arc<Mutex<f32>>,
    audio_muted: &Arc<AtomicBool>,
    transport: ConnectionTransport,
) {
    let last_kf_req: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));

    let dec_dg = Arc::clone(decoder);
    let tx_dg = events_tx.clone();
    let ctrl_dg = ctrl_tx.clone();
    let kf_dg = Arc::clone(&last_kf_req);
    let rtt_dg = Arc::clone(rtt_ms);
    let conn_dg = conn.clone();
    tokio::spawn(async move {
        let mut last = Instant::now();
        while let Ok(bytes) = conn_dg.read_datagram().await {
            if bytes.len() > 4 {
                handle_video_packet(
                    &bytes[4..],
                    &dec_dg,
                    &tx_dg,
                    &ctrl_dg,
                    &kf_dg,
                    &rtt_dg,
                    &mut last,
                    transport,
                )
                .await;
            }
        }
    });

    let dec_uni = Arc::clone(decoder);
    let tx_uni = events_tx.clone();
    let ctrl_uni = ctrl_tx.clone();
    let kf_uni = Arc::clone(&last_kf_req);
    let rtt_uni = Arc::clone(rtt_ms);
    let muted_uni = Arc::clone(audio_muted);
    let conn_uni = conn.clone();
    tokio::spawn(async move {
        let mut last = Instant::now();
        let mut audio_player: Option<AudioPlayer> = None;
        let mut audio_init_tried = false;
        while let Ok(mut recv) = conn_uni.accept_uni().await {
            let Ok(kind) = read_stream_kind(&mut recv).await else {
                continue;
            };
            let Ok(buf) = recv.read_to_end(MAX_FRAME_BYTES).await else {
                continue;
            };
            if buf.len() <= 4 {
                continue;
            }
            match kind {
                StreamKind::Video => {
                    handle_video_packet(
                        &buf[4..],
                        &dec_uni,
                        &tx_uni,
                        &ctrl_uni,
                        &kf_uni,
                        &rtt_uni,
                        &mut last,
                        transport,
                    )
                    .await;
                }
                StreamKind::Audio => {
                    if muted_uni.load(Ordering::Acquire) {
                        continue;
                    }
                    if !audio_init_tried {
                        audio_init_tried = true;
                        audio_player = AudioPlayer::start_default().ok();
                    }
                    if let Some(player) = audio_player.as_ref()
                        && let Ok(pkt) = decode_message::<AudioPacket>(&buf[4..])
                    {
                        player.push_packet(&pkt);
                    }
                }
                _ => {}
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
async fn handle_video_packet(
    payload: &[u8],
    decoder: &Arc<Mutex<TileDeltaDecoder>>,
    events_tx: &async_channel::Sender<ClientEvent>,
    ctrl_tx: &mpsc::UnboundedSender<ControlMsg>,
    last_kf_req: &Arc<Mutex<Option<Instant>>>,
    rtt_ms: &Arc<Mutex<f32>>,
    last_frame: &mut Instant,
    transport: ConnectionTransport,
) {
    if let Err(err) =
        handle_video_bytes(payload, decoder, events_tx, rtt_ms, last_frame, transport).await
    {
        tracing::debug!(%err, "video frame rejected; requesting keyframe");
        let mut guard = last_kf_req.lock();
        if guard.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
            *guard = Some(Instant::now());
            let _ = ctrl_tx.send(ControlMsg::RequestKeyframe);
        }
    }
}

async fn handle_video_bytes(
    payload: &[u8],
    decoder: &Arc<Mutex<TileDeltaDecoder>>,
    events_tx: &async_channel::Sender<ClientEvent>,
    rtt_ms: &Arc<Mutex<f32>>,
    last_frame: &mut Instant,
    transport: ConnectionTransport,
) -> Result<(), CoreError> {
    let packet: VideoPacket = decode_message(payload)?;
    let frame_out = {
        let mut dec = decoder.lock();
        dec.apply(&packet)?
            .map(|(w, h, tiles)| (w, h, tiles, dec.frame_bgra().to_vec()))
    };
    let Some((width, height, dirty_tiles, bgra)) = frame_out else {
        return Ok(());
    };
    let dt = last_frame.elapsed().as_secs_f32().max(0.001);
    *last_frame = Instant::now();
    let mbps = (payload.len() as f32 * 8.0) / (dt * 1_000_000.0);
    let current_rtt = *rtt_ms.lock();

    let _ = events_tx
        .send(ClientEvent::Frame(RemoteFrame {
            width,
            height,
            bgra,
            metrics: SessionMetrics {
                fps: (1.0 / dt).min(144.0),
                rtt_ms: current_rtt,
                mbps,
                width,
                height,
                dirty_tiles_last: dirty_tiles,
                transport,
            },
        }))
        .await;
    Ok(())
}
