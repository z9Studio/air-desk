use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use bytes::Bytes;
use parking_lot::Mutex;
use quinn::Connection;
use vexel_core::CoreError;
use vexel_media::capture::ScreenCapturer;
use vexel_media::{AudioCapturer, ClipboardSync, TileDeltaEncoder};
use vexel_proto::{ClipboardMsg, InputMsg, StreamKind, encode_message};

use crate::file_handler::handle_file_stream;
use crate::framed_io::{read_frame, read_stream_kind, write_frame, write_stream_kind};
use crate::session_host::InjectorFactory;

pub(crate) fn spawn_video_loop(
    conn: Connection,
    capturer: Arc<Mutex<Box<dyn ScreenCapturer>>>,
    fps: Arc<AtomicU8>,
    force_keyframe: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut encoder = TileDeltaEncoder::new();
        let start = Instant::now();
        while alive.load(Ordering::Acquire) {
            let interval =
                Duration::from_micros(1_000_000 / u64::from(fps.load(Ordering::Acquire).max(5)));
            let tick_start = Instant::now();
            if force_keyframe.swap(false, Ordering::AcqRel) {
                encoder.request_keyframe();
            }

            let packet_res = tokio::task::block_in_place(|| -> Result<Option<_>, CoreError> {
                let frame = capturer.lock().capture_bgra()?;
                let ts = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
                encoder.encode(frame.width, frame.height, &frame.bgra, ts)
            });

            if let Ok(Some(pkt)) = packet_res
                && let Ok(bytes) = encode_message(&pkt)
            {
                let max_dg = conn.max_datagram_size().unwrap_or(0);
                let frame_bytes = Bytes::from(bytes);
                if frame_bytes.len() <= max_dg && conn.send_datagram(frame_bytes.clone()).is_ok() {
                } else if let Ok(mut uni) = conn.open_uni().await {
                    let _ = write_stream_kind(&mut uni, StreamKind::Video).await;
                    let _ = uni.write_all(&frame_bytes).await;
                    let _ = uni.finish();
                }
            }

            if let Some(sleep_dur) = interval.checked_sub(tick_start.elapsed()) {
                tokio::time::sleep(sleep_dur).await;
            }
        }
    })
}

pub(crate) fn spawn_audio_loop(
    conn: Connection,
    allow_audio: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut capturer: Option<AudioCapturer> = None;
        while alive.load(Ordering::Acquire) {
            if !allow_audio.load(Ordering::Acquire) {
                capturer = None;
                tokio::time::sleep(Duration::from_millis(120)).await;
                continue;
            }
            if capturer.is_none() {
                capturer = AudioCapturer::start_default().ok();
                if capturer.is_none() {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
            }
            let mut pending = Vec::new();
            if let Some(cap) = capturer.as_ref() {
                while let Some(pkt) = cap.try_recv() {
                    pending.push(pkt);
                }
            }
            for pkt in pending {
                if let Ok(bytes) = encode_message(&pkt)
                    && let Ok(mut uni) = conn.open_uni().await
                {
                    let _ = write_stream_kind(&mut uni, StreamKind::Audio).await;
                    let _ = uni.write_all(&bytes).await;
                    let _ = uni.finish();
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_aux_streams(
    conn: Connection,
    injector_factory: &InjectorFactory,
    file_root: PathBuf,
    input_bounds: Arc<Mutex<(i32, i32, u32, u32)>>,
    allow_keyboard_mouse: Arc<AtomicBool>,
    allow_clipboard: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
) -> tokio::task::JoinHandle<()> {
    let injector = Arc::new(Mutex::new(injector_factory().ok()));
    let clipboard = Arc::new(Mutex::new(ClipboardSync::new().ok()));

    tokio::spawn(async move {
        while alive.load(Ordering::Acquire) {
            let Ok((mut send, mut recv)) = conn.accept_bi().await else {
                break;
            };
            let Ok(kind) = read_stream_kind(&mut recv).await else {
                continue;
            };
            let inj = Arc::clone(&injector);
            let clip = Arc::clone(&clipboard);
            let bounds = Arc::clone(&input_bounds);
            let km = Arc::clone(&allow_keyboard_mouse);
            let cl = Arc::clone(&allow_clipboard);
            let root = file_root.clone();

            tokio::spawn(async move {
                match kind {
                    StreamKind::Input => {
                        while let Ok(Some(msg)) = read_frame::<InputMsg>(&mut recv).await {
                            let (ox, oy, sw, sh) = *bounds.lock();
                            if km.load(Ordering::Acquire)
                                && let Some(guard) = inj.lock().as_mut()
                            {
                                let _ = guard.inject(&msg, ox, oy, sw, sh);
                            }
                        }
                    }
                    StreamKind::Clipboard => {
                        let mut poll_tick = tokio::time::interval(Duration::from_millis(400));
                        loop {
                            tokio::select! {
                                res = read_frame::<ClipboardMsg>(&mut recv) => {
                                    let Ok(Some(msg)) = res else { break; };
                                    if cl.load(Ordering::Acquire) && let Some(guard) = clip.lock().as_mut() {
                                        let _ = guard.apply_remote(&msg);
                                    }
                                }
                                _ = poll_tick.tick() => {
                                    if !cl.load(Ordering::Acquire) { continue; }
                                    let changed = clip.lock().as_mut().and_then(ClipboardSync::poll_change);
                                    if let Some(msg) = changed
                                        && write_frame(&mut send, &msg).await.is_err()
                                    {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    StreamKind::FileTransfer => {
                        let _ = handle_file_stream(&root, &mut send, &mut recv).await;
                    }
                    _ => {}
                }
            });
        }
    })
}
