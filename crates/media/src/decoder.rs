use lz4_flex::decompress_size_prepended;
use vexel_core::CoreError;
use vexel_proto::{DirtyTile, VideoPacket};

use crate::codec::TILE_SIZE;

/// Reconstructs a full BGRA frame buffer from keyframes and tile deltas.
pub struct TileDeltaDecoder {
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
            width: 0,
            height: 0,
            bgra: Vec::new(),
        }
    }

    /// Applies an incoming [`VideoPacket`] and returns `(width, height, dirty_tiles_count)`.
    pub fn apply(&mut self, packet: &VideoPacket) -> Result<(u32, u32, usize), CoreError> {
        match packet {
            VideoPacket::Keyframe {
                width,
                height,
                lz4_bgra,
                ..
            } => {
                let raw = decompress_size_prepended(lz4_bgra)
                    .map_err(|err| CoreError::Media(format!("keyframe lz4 error: {err}")))?;
                let expected = (*width as usize)
                    .saturating_mul(*height as usize)
                    .saturating_mul(4);
                if raw.len() != expected {
                    return Err(CoreError::Media("keyframe size mismatch".to_owned()));
                }
                self.width = *width;
                self.height = *height;
                self.bgra = raw;
                let cols = (*width).div_ceil(TILE_SIZE) as usize;
                let rows = (*height).div_ceil(TILE_SIZE) as usize;
                Ok((*width, *height, cols * rows))
            }
            VideoPacket::TileDelta {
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
                for tile in tiles {
                    let raw = decompress_size_prepended(&tile.lz4_bgra)
                        .map_err(|err| CoreError::Media(format!("tile lz4 error: {err}")))?;
                    blit_tile_bgra(self.width, self.height, &mut self.bgra, tile, &raw)?;
                }
                Ok((self.width, self.height, tiles.len()))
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
