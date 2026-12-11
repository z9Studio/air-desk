use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::identity::ProtoError;

/// Maximum wire frame size (16 MiB, ample for 4K/5K initial keyframes and file chunks).
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// Encodes any serializable message with a 4-byte little-endian length prefix.
pub fn encode_message<T: Serialize>(msg: &T) -> Result<Vec<u8>, ProtoError> {
    let payload = postcard::to_allocvec(msg).map_err(|err| ProtoError::Wire(err.to_string()))?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(ProtoError::FrameTooLarge {
            size: payload.len(),
            max: MAX_FRAME_BYTES,
        });
    }
    let len_u32 = u32::try_from(payload.len()).map_err(|_| ProtoError::FrameTooLarge {
        size: payload.len(),
        max: MAX_FRAME_BYTES,
    })?;
    let mut framed = Vec::with_capacity(4 + payload.len());
    framed.extend_from_slice(&len_u32.to_le_bytes());
    framed.extend_from_slice(&payload);
    Ok(framed)
}

/// Decodes a postcard payload after framing length validation.
pub fn decode_message<T: DeserializeOwned>(payload: &[u8]) -> Result<T, ProtoError> {
    if payload.len() > MAX_FRAME_BYTES {
        return Err(ProtoError::FrameTooLarge {
            size: payload.len(),
            max: MAX_FRAME_BYTES,
        });
    }
    postcard::from_bytes(payload).map_err(|err| ProtoError::Wire(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{InputMsg, KeyCode};

    #[test]
    fn test_encode_decode_roundtrip() {
        let msg = InputMsg::Key {
            code: KeyCode::Enter,
            down: true,
        };
        let bytes = encode_message(&msg).expect("encode");
        let len = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        assert_eq!(len, bytes.len() - 4);
        let decoded: InputMsg = decode_message(&bytes[4..]).expect("decode");
        assert_eq!(decoded, msg);
    }
}
