use std::borrow::Cow;

use arboard::{Clipboard, ImageData};
use lz4_flex::{compress_prepend_size, decompress_size_prepended};
use vexel_core::CoreError;
use vexel_proto::ClipboardMsg;

/// Deduplicated cross-platform clipboard reader/writer (`arboard` + `blake3`).
pub struct ClipboardSync {
    clipboard: Clipboard,
    last_hash: Option<[u8; 32]>,
}

impl ClipboardSync {
    /// Opens the OS clipboard handle.
    pub fn new() -> Result<Self, CoreError> {
        let clipboard = Clipboard::new()
            .map_err(|err| CoreError::Media(format!("clipboard unavailable: {err}")))?;
        Ok(Self {
            clipboard,
            last_hash: None,
        })
    }

    /// Polls local clipboard and returns a message only when content changed externally.
    pub fn poll_change(&mut self) -> Option<ClipboardMsg> {
        if let Ok(text) = self.clipboard.get_text()
            && !text.is_empty()
        {
            let hash = *blake3::hash(text.as_bytes()).as_bytes();
            if self.last_hash != Some(hash) {
                self.last_hash = Some(hash);
                return Some(ClipboardMsg::Text { hash, text });
            }
            return None;
        }

        if let Ok(img) = self.clipboard.get_image() {
            let hash = *blake3::hash(&img.bytes).as_bytes();
            if self.last_hash != Some(hash) {
                self.last_hash = Some(hash);
                let lz4_rgba = compress_prepend_size(&img.bytes);
                return Some(ClipboardMsg::Image {
                    hash,
                    width: u32::try_from(img.width).unwrap_or(0),
                    height: u32::try_from(img.height).unwrap_or(0),
                    lz4_rgba,
                });
            }
        }
        None
    }

    /// Applies an incoming remote clipboard message without re-triggering echo.
    pub fn apply_remote(&mut self, msg: &ClipboardMsg) -> Result<(), CoreError> {
        match msg {
            ClipboardMsg::Text { hash, text } => {
                if self.last_hash == Some(*hash) {
                    return Ok(());
                }
                self.last_hash = Some(*hash);
                self.clipboard
                    .set_text(text.clone())
                    .map_err(|err| CoreError::Media(format!("set clipboard text failed: {err}")))
            }
            ClipboardMsg::Image {
                hash,
                width,
                height,
                lz4_rgba,
            } => {
                if self.last_hash == Some(*hash) {
                    return Ok(());
                }
                let raw = decompress_size_prepended(lz4_rgba)
                    .map_err(|err| CoreError::Media(format!("clipboard lz4 failed: {err}")))?;
                self.last_hash = Some(*hash);
                self.clipboard
                    .set_image(ImageData {
                        width: *width as usize,
                        height: *height as usize,
                        bytes: Cow::Owned(raw),
                    })
                    .map_err(|err| CoreError::Media(format!("set clipboard image failed: {err}")))
            }
        }
    }
}
