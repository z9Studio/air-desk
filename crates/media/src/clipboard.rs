use std::borrow::Cow;

use arboard::{Clipboard, ImageData};
use lz4_flex::{compress, decompress};
use vexel_core::CoreError;
use vexel_proto::ClipboardMsg;

const MAX_CLIPBOARD_IMAGE_BYTES: usize = 32 * 1024 * 1024;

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

        if let Ok(img) = self.clipboard.get_image()
            && img.bytes.len() <= MAX_CLIPBOARD_IMAGE_BYTES
        {
            let hash = *blake3::hash(&img.bytes).as_bytes();
            if self.last_hash != Some(hash) {
                self.last_hash = Some(hash);
                let lz4_rgba = compress(&img.bytes);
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
                let expected = usize::try_from(*width)
                    .ok()
                    .and_then(|w| usize::try_from(*height).ok().and_then(|h| w.checked_mul(h)))
                    .and_then(|px| px.checked_mul(4))
                    .ok_or_else(|| CoreError::Media("clipboard image size overflow".to_owned()))?;
                if expected == 0 || expected > MAX_CLIPBOARD_IMAGE_BYTES {
                    return Err(CoreError::Media(
                        "clipboard image exceeds 32 MiB limit".to_owned(),
                    ));
                }
                let raw = decompress(lz4_rgba, expected)
                    .map_err(|err| CoreError::Media(format!("clipboard lz4 failed: {err}")))?;
                if raw.len() != expected {
                    return Err(CoreError::Media(
                        "clipboard image byte length mismatch".to_owned(),
                    ));
                }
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
