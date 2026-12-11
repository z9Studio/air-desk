//! Cross-platform screen capture, tile-delta codec, input injection, clipboard, and file transfer.

pub mod capture;
pub mod clipboard;
pub mod codec;
pub mod decoder;
pub mod files;
pub mod input;

pub use capture::{CapturedFrame, ScreenCapturer, SyntheticCapturer, XcapCapturer};
pub use clipboard::ClipboardSync;
pub use codec::{TILE_SIZE, TileDeltaEncoder};
pub use decoder::TileDeltaDecoder;
pub use files::{list_directory, read_file_chunk, resolve_safe_path, write_file_chunk};
pub use input::{EnigoInjector, InputInjector, NoopInjector};
