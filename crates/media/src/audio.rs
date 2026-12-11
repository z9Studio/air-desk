use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use cpal::{SampleFormat, StreamConfig};
use vexel_core::CoreError;
use vexel_proto::AudioPacket;

const MAX_AUDIO_PCM_BYTES: usize = 512 * 1024;

/// Compresses interleaved `i16` PCM samples into a wire [`AudioPacket`].
#[must_use]
pub fn encode_audio_packet(
    seq: u64,
    sample_rate: u32,
    channels: u16,
    samples: &[i16],
) -> AudioPacket {
    let mut raw = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        raw.extend_from_slice(&s.to_le_bytes());
    }
    AudioPacket {
        seq,
        sample_rate,
        channels,
        lz4_i16_pcm: lz4_flex::compress(&raw),
    }
}

/// Decompresses a wire [`AudioPacket`] into `i16` PCM samples with bounded size validation.
pub fn decode_audio_packet(pkt: &AudioPacket) -> Result<Vec<i16>, CoreError> {
    if pkt.sample_rate == 0 || pkt.channels == 0 {
        return Err(CoreError::Media("invalid audio stream params".to_owned()));
    }
    let raw = lz4_flex::decompress(&pkt.lz4_i16_pcm, MAX_AUDIO_PCM_BYTES)
        .map_err(|err| CoreError::Media(format!("audio decompress failed: {err}")))?;
    Ok(raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| i16::from_le_bytes(c))
        .collect())
}

/// Captures host input audio on a dedicated OS thread and yields compressed [`AudioPacket`]s.
pub struct AudioCapturer {
    stop: Arc<AtomicBool>,
    rx: std::sync::mpsc::Receiver<AudioPacket>,
}

impl AudioCapturer {
    /// Starts capturing from the default OS audio input device.
    pub fn start_default() -> Result<Self, CoreError> {
        let host = cpal::default_host();
        let dev = host
            .default_input_device()
            .ok_or_else(|| CoreError::Media("no audio input device".to_owned()))?;
        let supported = dev
            .default_input_config()
            .map_err(|err| CoreError::Media(err.to_string()))?;
        let fmt = supported.sample_format();
        let cfg: StreamConfig = supported.into();
        let rate = cfg.sample_rate;
        let channels = cfg.channels;
        let (tx, rx) = std::sync::mpsc::sync_channel::<AudioPacket>(32);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);

        std::thread::Builder::new()
            .name("airdesk-audio-tx".to_owned())
            .spawn(move || run_capture_thread(&dev, cfg, fmt, rate, channels, tx, &stop_bg))
            .map_err(|err| CoreError::Media(err.to_string()))?;

        Ok(Self { stop, rx })
    }

    /// Receives the next compressed audio packet if ready.
    #[must_use]
    pub fn try_recv(&self) -> Option<AudioPacket> {
        self.rx.try_recv().ok()
    }
}

impl Drop for AudioCapturer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

#[allow(clippy::cast_possible_truncation)]
fn run_capture_thread(
    dev: &cpal::Device,
    cfg: StreamConfig,
    fmt: SampleFormat,
    rate: u32,
    channels: u16,
    tx: std::sync::mpsc::SyncSender<AudioPacket>,
    stop: &AtomicBool,
) {
    let err_fn = |err| {
        let _ = err;
    };
    let send_samples = move |seq: &mut u64, samples: &[i16]| {
        if samples.is_empty() {
            return;
        }
        *seq = seq.wrapping_add(1);
        let _ = tx.try_send(encode_audio_packet(*seq, rate, channels, samples));
    };
    let mut seq = 0u64;
    let stream = match fmt {
        SampleFormat::F32 => dev.build_input_stream(
            cfg,
            move |data: &[f32], _| {
                let pcm: Vec<i16> = data
                    .iter()
                    .map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
                    .collect();
                send_samples(&mut seq, &pcm);
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => dev.build_input_stream(
            cfg,
            move |data: &[i16], _| send_samples(&mut seq, data),
            err_fn,
            None,
        ),
        _ => return,
    };
    let Ok(stream) = stream else { return };
    if stream.play().is_err() {
        return;
    }
    while !stop.load(Ordering::Acquire) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
