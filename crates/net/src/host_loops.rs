use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use bytes::Bytes;
use parking_lot::Mutex;
use quinn::Connection;
use vexel_core::CoreError;
use vexel_media::capture::ScreenCapturer;
use vexel_media::{ClipboardSync, TileDeltaEncoder};
use vexel_proto::{ClipboardMsg, InputMsg, StreamKind, encode_message};

use crate::file_handler::handle_file_stream;
use crate::framed_io::{read_frame, read_stream_kind, write_frame, write_stream_kind};
use crate::session_host::InjectorFactory;

pub(crate) fn spawn_video_loop(
    conn: Connection,
    mut capturer: Box<dyn ScreenCapturer>,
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
                let frame = capturer.capture_bgra()?;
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

            let elapsed = tick_start.elapsed();
            if let Some(sleep_dur) = interval.checked_sub(elapsed) {
                tokio::time::sleep(sleep_dur).await;
            }
        }
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_aux_streams(
    conn: Connection,
    injector_factory: &InjectorFactory,
    file_root: PathBuf,
    origin_x: i32,
    origin_y: i32,
    screen_w: u32,
    screen_h: u32,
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
            let km = Arc::clone(&allow_keyboard_mouse);
            let cl = Arc::clone(&allow_clipboard);
            let root = file_root.clone();

            tokio::spawn(async move {
                match kind {
                    StreamKind::Input => {
                        while let Ok(Some(msg)) = read_frame::<InputMsg>(&mut recv).await {
                            if km.load(Ordering::Acquire)
                                && let Some(guard) = inj.lock().as_mut()
                            {
                                let _ = guard.inject(&msg, origin_x, origin_y, screen_w, screen_h);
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
