use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use cpal::{SampleFormat, StreamConfig};
use vexel_core::CoreError;
use vexel_proto::AudioPacket;

use crate::audio::decode_audio_packet;

const MAX_PLAYBACK_SAMPLES: usize = 96_000;

/// Plays decoded remote [`AudioPacket`]s on the client's default OS audio output device.
pub struct AudioPlayer {
    stop: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    ring: Arc<Mutex<VecDeque<i16>>>,
    out_rate: u32,
    out_channels: u16,
}

impl AudioPlayer {
    /// Opens the default audio output stream (fails gracefully if unavailable).
    pub fn start_default() -> Result<Self, CoreError> {
        let host = cpal::default_host();
        let dev = host
            .default_output_device()
            .ok_or_else(|| CoreError::Media("no audio output device".to_owned()))?;
        let supported = dev
            .default_output_config()
            .map_err(|err| CoreError::Media(err.to_string()))?;
        let fmt = supported.sample_format();
        let cfg: StreamConfig = supported.into();
        let out_rate = cfg.sample_rate;
        let out_channels = cfg.channels;
        let stop = Arc::new(AtomicBool::new(false));
        let muted = Arc::new(AtomicBool::new(false));
        let ring = Arc::new(Mutex::new(VecDeque::with_capacity(MAX_PLAYBACK_SAMPLES)));
        let (stop_bg, ring_bg) = (Arc::clone(&stop), Arc::clone(&ring));

        std::thread::Builder::new()
            .name("airdesk-audio-rx".to_owned())
            .spawn(move || run_playback_thread(&dev, cfg, fmt, ring_bg, &stop_bg))
            .map_err(|err| CoreError::Media(err.to_string()))?;

        Ok(Self {
            stop,
            muted,
            ring,
            out_rate,
            out_channels,
        })
    }

    /// Toggles playback mute without tearing down the audio stream.
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Release);
    }

    /// Decodes and queues remote audio frames into the bounded playback ring buffer.
    pub fn push_packet(&self, pkt: &AudioPacket) {
        if self.muted.load(Ordering::Acquire) {
            return;
        }
        let Ok(samples) = decode_audio_packet(pkt) else {
            return;
        };
        let adapted = resample_channels(
            &samples,
            pkt.sample_rate,
            pkt.channels,
            self.out_rate,
            self.out_channels,
        );
        if let Ok(mut q) = self.ring.lock() {
            for s in adapted {
                if q.len() >= MAX_PLAYBACK_SAMPLES {
                    let _ = q.pop_front();
                }
                q.push_back(s);
            }
        }
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn run_playback_thread(
    dev: &cpal::Device,
    cfg: StreamConfig,
    fmt: SampleFormat,
    ring: Arc<Mutex<VecDeque<i16>>>,
    stop: &AtomicBool,
) {
    let err_fn = |err| {
        let _ = err;
    };
    let stream = match fmt {
        SampleFormat::F32 => dev.build_output_stream(
            cfg,
            move |out: &mut [f32], _| {
                if let Ok(mut q) = ring.lock() {
                    for slot in out.iter_mut() {
                        *slot = q.pop_front().map_or(0.0, |s| f32::from(s) / 32768.0);
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => dev.build_output_stream(
            cfg,
            move |out: &mut [i16], _| {
                if let Ok(mut q) = ring.lock() {
                    for slot in out.iter_mut() {
                        *slot = q.pop_front().unwrap_or(0);
                    }
                }
            },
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

/// Converts interleaved `i16` frames across channel counts and sample rates via nearest step.
#[must_use]
pub fn resample_channels(
    input: &[i16],
    in_rate: u32,
    in_ch: u16,
    out_rate: u32,
    out_ch: u16,
) -> Vec<i16> {
    let ich = usize::from(in_ch.max(1));
    let och = usize::from(out_ch.max(1));
    let in_frames = input.len() / ich;
    if in_frames == 0 || in_rate == 0 || out_rate == 0 {
        return Vec::new();
    }
    if in_rate == out_rate && ich == och {
        return input.to_vec();
    }
    let ratio = u64::try_from(in_frames).unwrap_or(1) * u64::from(out_rate) / u64::from(in_rate);
    let out_frames = usize::try_from(ratio.max(1)).unwrap_or(in_frames);
    let mut out = Vec::with_capacity(out_frames * och);
    for of in 0..out_frames {
        let src_f = (of * in_frames / out_frames).min(in_frames - 1);
        for c in 0..och {
            out.push(input[src_f * ich + c.min(ich - 1)]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::encode_audio_packet;

    #[test]
    fn test_audio_encode_decode_resample_roundtrip() {
        let samples = vec![100i16, -200, 300, -400, 500, -600];
        let pkt = encode_audio_packet(1, 48_000, 2, &samples);
        assert_eq!(decode_audio_packet(&pkt).expect("decode"), samples);
        let resampled = resample_channels(&samples, 48_000, 2, 24_000, 1);
        assert_eq!(resampled.len(), 1);
    }
}
