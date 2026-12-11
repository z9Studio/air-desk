//! Cross-platform screen capture, tile-delta codec, input injection, clipboard, and file transfer.

pub mod audio;
pub mod audio_playback;
pub mod capture;
pub mod clipboard;
pub mod codec;
pub mod decoder;
pub mod files;
pub mod input;

pub use audio::{AudioCapturer, decode_audio_packet, encode_audio_packet};
pub use audio_playback::{AudioPlayer, resample_channels};
pub use capture::{CapturedFrame, ScreenCapturer, SyntheticCapturer, XcapCapturer};
pub use clipboard::ClipboardSync;
pub use codec::{TILE_SIZE, TileDeltaEncoder};
pub use decoder::TileDeltaDecoder;
pub use files::{list_directory, resolve_safe_path};
pub use input::{EnigoInjector, InputInjector, NoopInjector};
