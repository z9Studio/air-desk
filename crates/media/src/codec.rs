use lz4_flex::compress;
use vexel_core::CoreError;
use vexel_proto::{DirtyTile, VideoPacket};

/// Square tile size in pixels for BLAKE3 damage tracking.
pub const TILE_SIZE: u32 = 64;

/// Stateful encoder that tracks `64x64` BGRA tiles with `blake3` hashes and compresses dirty tiles with LZ4.
pub struct TileDeltaEncoder {
    seq: u64,
    width: u32,
    height: u32,
    tile_hashes: Vec<[u8; 32]>,
    force_keyframe: bool,
}

impl Default for TileDeltaEncoder {
    fn default() -> Self {
        Self::new()
    }
}

impl TileDeltaEncoder {
    /// Creates a new encoder ready to emit an initial keyframe.
    #[must_use]
    pub fn new() -> Self {
        Self {
            seq: 0,
            width: 0,
            height: 0,
            tile_hashes: Vec::new(),
            force_keyframe: true,
        }
    }

    /// Forces the next encoded packet to be a full keyframe.
    pub fn request_keyframe(&mut self) {
        self.force_keyframe = true;
    }

    /// Encodes a BGRA frame into either a full `Keyframe` or a minimal `TileDelta` (returns `None` when static).
    pub fn encode(
        &mut self,
        width: u32,
        height: u32,
        bgra: &[u8],
        timestamp_us: u64,
    ) -> Result<Option<VideoPacket>, CoreError> {
        let expected_len = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        if bgra.len() != expected_len {
            return Err(CoreError::Media(format!(
                "frame buffer size mismatch: got {}, expected {expected_len}",
                bgra.len()
            )));
        }

        let cols = width.div_ceil(TILE_SIZE);
        let rows = height.div_ceil(TILE_SIZE);
        let tile_count = (cols as usize).saturating_mul(rows as usize);

        let resolution_changed = self.width != width || self.height != height;
        if self.force_keyframe || resolution_changed || self.tile_hashes.len() != tile_count {
            self.width = width;
            self.height = height;
            self.force_keyframe = false;
            self.tile_hashes = compute_all_tile_hashes(width, height, bgra, cols, rows);
            self.seq = self.seq.wrapping_add(1);
            let lz4_bgra = compress(bgra);
            return Ok(Some(VideoPacket::Keyframe {
                seq: self.seq,
                timestamp_us,
                width,
                height,
                lz4_bgra,
            }));
        }

        let mut dirty_tiles = Vec::new();
        let mut scratch = Vec::with_capacity((TILE_SIZE * TILE_SIZE * 4) as usize);

        for ty in 0..rows {
            for tx in 0..cols {
                let tile_idx = (ty * cols + tx) as usize;
                let hash = hash_tile_bgra(width, height, bgra, tx, ty);
                if self.tile_hashes[tile_idx] != hash {
                    self.tile_hashes[tile_idx] = hash;
                    extract_tile_bgra(width, height, bgra, tx, ty, &mut scratch);
                    let tw = TILE_SIZE.min(width - tx * TILE_SIZE);
                    let th = TILE_SIZE.min(height - ty * TILE_SIZE);
                    dirty_tiles.push(DirtyTile {
                        tx: u16::try_from(tx).unwrap_or(u16::MAX),
                        ty: u16::try_from(ty).unwrap_or(u16::MAX),
                        width: u16::try_from(tw).unwrap_or(u16::MAX),
                        height: u16::try_from(th).unwrap_or(u16::MAX),
                        lz4_bgra: compress(&scratch),
                    });
                }
            }
        }

        if dirty_tiles.is_empty() {
            return Ok(None);
        }

        self.seq = self.seq.wrapping_add(1);
        Ok(Some(VideoPacket::TileDelta {
            seq: self.seq,
            timestamp_us,
            width,
            height,
            tiles: dirty_tiles,
        }))
    }
}

fn compute_all_tile_hashes(
    width: u32,
    height: u32,
    bgra: &[u8],
    cols: u32,
    rows: u32,
) -> Vec<[u8; 32]> {
    let mut hashes = Vec::with_capacity((cols * rows) as usize);
    for ty in 0..rows {
        for tx in 0..cols {
            hashes.push(hash_tile_bgra(width, height, bgra, tx, ty));
        }
    }
    hashes
}

fn hash_tile_bgra(width: u32, height: u32, bgra: &[u8], tx: u32, ty: u32) -> [u8; 32] {
    let x0 = tx * TILE_SIZE;
    let y0 = ty * TILE_SIZE;
    let tw = TILE_SIZE.min(width - x0);
    let th = TILE_SIZE.min(height - y0);
    let stride = (width as usize) * 4;
    let row_bytes = (tw as usize) * 4;

    let mut hasher = blake3::Hasher::new();
    for row in 0..th {
        let start = ((y0 + row) as usize) * stride + (x0 as usize) * 4;
        hasher.update(&bgra[start..start + row_bytes]);
    }
    *hasher.finalize().as_bytes()
}

fn extract_tile_bgra(width: u32, height: u32, bgra: &[u8], tx: u32, ty: u32, out: &mut Vec<u8>) {
    out.clear();
    let x0 = tx * TILE_SIZE;
    let y0 = ty * TILE_SIZE;
    let tw = TILE_SIZE.min(width - x0);
    let th = TILE_SIZE.min(height - y0);
    let stride = (width as usize) * 4;
    let row_bytes = (tw as usize) * 4;

    for row in 0..th {
        let start = ((y0 + row) as usize) * stride + (x0 as usize) * 4;
        out.extend_from_slice(&bgra[start..start + row_bytes]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{ScreenCapturer as _, SyntheticCapturer};
    use crate::decoder::TileDeltaDecoder;

    #[test]
    fn test_tile_delta_roundtrip_and_static_skip() {
        let mut cap = SyntheticCapturer::new(160, 120);
        let mut enc = TileDeltaEncoder::new();
        let mut dec = TileDeltaDecoder::new();

        let f1 = cap.capture_bgra().expect("frame 1");
        let pkt1 = enc
            .encode(f1.width, f1.height, &f1.bgra, 1)
            .expect("encode 1")
            .expect("keyframe expected");
        assert!(matches!(pkt1, VideoPacket::Keyframe { .. }));
        dec.apply(&pkt1).expect("apply 1");
        assert_eq!(dec.frame_bgra(), f1.bgra.as_slice());

        let static_pkt = enc
            .encode(f1.width, f1.height, &f1.bgra, 2)
            .expect("static");
        assert!(static_pkt.is_none());

        let f2 = cap.capture_bgra().expect("frame 2");
        let pkt2 = enc
            .encode(f2.width, f2.height, &f2.bgra, 3)
            .expect("encode 2")
            .expect("delta expected");
        assert!(matches!(pkt2, VideoPacket::TileDelta { .. }));
        dec.apply(&pkt2).expect("apply 2");
        assert_eq!(dec.frame_bgra(), f2.bgra.as_slice());
    }
}
