use lz4_flex::decompress;
use vexel_core::CoreError;
use vexel_proto::{DirtyTile, VideoPacket};

use crate::codec::TILE_SIZE;

const MAX_FRAME_PIXELS: usize = 8192 * 4608;

/// Reconstructs a full BGRA frame buffer from keyframes and tile deltas.
pub struct TileDeltaDecoder {
    last_seq: u64,
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

impl Default for TileDeltaDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl TileDeltaDecoder {
    /// Creates an empty decoder awaiting a keyframe.
    #[must_use]
    pub fn new() -> Self {
        Self {
            last_seq: 0,
            width: 0,
            height: 0,
            bgra: Vec::new(),
        }
    }

    /// Applies an incoming [`VideoPacket`] in strict `seq` order.
    /// Returns `Ok(None)` when a stale packet is ignored.
    pub fn apply(&mut self, packet: &VideoPacket) -> Result<Option<(u32, u32, usize)>, CoreError> {
        match packet {
            VideoPacket::Keyframe {
                seq,
                width,
                height,
                lz4_bgra,
                ..
            } => {
                if self.last_seq > 0 && *seq <= self.last_seq {
                    return Ok(None);
                }
                let expected = checked_frame_bytes(*width, *height)?;
                let raw = decompress(lz4_bgra, expected)
                    .map_err(|err| CoreError::Media(format!("keyframe lz4 error: {err}")))?;
                if raw.len() != expected {
                    return Err(CoreError::Media("keyframe size mismatch".to_owned()));
                }
                self.last_seq = *seq;
                self.width = *width;
                self.height = *height;
                self.bgra = raw;
                let cols = (*width).div_ceil(TILE_SIZE) as usize;
                let rows = (*height).div_ceil(TILE_SIZE) as usize;
                Ok(Some((*width, *height, cols * rows)))
            }
            VideoPacket::TileDelta {
                seq,
                width,
                height,
                tiles,
                ..
            } => {
                if self.width != *width || self.height != *height || self.bgra.is_empty() {
                    return Err(CoreError::Media(
                        "received tile delta before initial keyframe".to_owned(),
                    ));
                }
                if *seq <= self.last_seq {
                    return Ok(None);
                }
                if *seq != self.last_seq + 1 {
                    return Err(CoreError::Media(format!(
                        "video sequence gap ({} -> {}); keyframe required",
                        self.last_seq, seq
                    )));
                }
                for tile in tiles {
                    let expected = checked_tile_bytes(tile)?;
                    let raw = decompress(&tile.lz4_bgra, expected)
                        .map_err(|err| CoreError::Media(format!("tile lz4 error: {err}")))?;
                    blit_tile_bgra(self.width, self.height, &mut self.bgra, tile, &raw)?;
                }
                self.last_seq = *seq;
                Ok(Some((self.width, self.height, tiles.len())))
            }
        }
    }

    /// Returns a slice of the current decoded BGRA buffer.
    #[must_use]
    pub fn frame_bgra(&self) -> &[u8] {
        &self.bgra
    }

    /// Returns the decoded dimensions `(width, height)`.
    #[must_use]
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

fn checked_frame_bytes(width: u32, height: u32) -> Result<usize, CoreError> {
    let pixels = usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
        .ok_or_else(|| CoreError::Media("frame dimensions overflow".to_owned()))?;
    if pixels == 0 || pixels > MAX_FRAME_PIXELS {
        return Err(CoreError::Media(
            "frame resolution out of bounds".to_owned(),
        ));
    }
    pixels
        .checked_mul(4)
        .ok_or_else(|| CoreError::Media("frame byte size overflow".to_owned()))
}

fn checked_tile_bytes(tile: &DirtyTile) -> Result<usize, CoreError> {
    let w = u32::from(tile.width);
    let h = u32::from(tile.height);
    if w == 0 || h == 0 || w > TILE_SIZE || h > TILE_SIZE {
        return Err(CoreError::Media("dirty tile dimensions invalid".to_owned()));
    }
    Ok((w as usize) * (h as usize) * 4)
}

fn blit_tile_bgra(
    width: u32,
    height: u32,
    dst: &mut [u8],
    tile: &DirtyTile,
    src: &[u8],
) -> Result<(), CoreError> {
    let x0 = u32::from(tile.tx) * TILE_SIZE;
    let y0 = u32::from(tile.ty) * TILE_SIZE;
    let tw = u32::from(tile.width);
    let th = u32::from(tile.height);
    if x0 + tw > width || y0 + th > height {
        return Err(CoreError::Media("dirty tile out of bounds".to_owned()));
    }
    let expected = (tw as usize) * (th as usize) * 4;
    if src.len() != expected {
        return Err(CoreError::Media(
            "dirty tile payload size mismatch".to_owned(),
        ));
    }
    let stride = (width as usize) * 4;
    let row_bytes = (tw as usize) * 4;
    for row in 0..th {
        let dst_start = ((y0 + row) as usize) * stride + (x0 as usize) * 4;
        let src_start = (row as usize) * row_bytes;
        dst[dst_start..dst_start + row_bytes]
            .copy_from_slice(&src[src_start..src_start + row_bytes]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decoder_rejects_gap_before_keyframe_and_oversize() {
        let mut dec = TileDeltaDecoder::new();
        let delta = VideoPacket::TileDelta {
            seq: 2,
            timestamp_us: 0,
            width: 64,
            height: 64,
            tiles: vec![],
        };
        assert!(dec.apply(&delta).is_err());

        let huge = VideoPacket::Keyframe {
            seq: 1,
            timestamp_us: 0,
            width: 50_000,
            height: 50_000,
            lz4_bgra: vec![0u8; 8],
        };
        assert!(dec.apply(&huge).is_err());

        let kf = VideoPacket::Keyframe {
            seq: 2,
            timestamp_us: 0,
            width: 64,
            height: 64,
            lz4_bgra: lz4_flex::compress(&vec![0u8; 64 * 64 * 4]),
        };
        assert!(dec.apply(&kf).expect("valid keyframe").is_some());

        let stale = VideoPacket::TileDelta {
            seq: 1,
            timestamp_us: 0,
            width: 64,
            height: 64,
            tiles: vec![],
        };
        assert!(dec.apply(&stale).expect("stale ignored").is_none());

        let gap = VideoPacket::TileDelta {
            seq: 4,
            timestamp_us: 0,
            width: 64,
            height: 64,
            tiles: vec![],
        };
        assert!(dec.apply(&gap).is_err());
    }
}
