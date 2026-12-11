use quinn::{RecvStream, SendStream};
use serde::Serialize;
use serde::de::DeserializeOwned;
use vexel_core::CoreError;
use vexel_proto::{MAX_FRAME_BYTES, StreamKind, decode_message, encode_message};

/// Writes a 1-byte [`StreamKind`] header to a freshly opened QUIC stream.
pub async fn write_stream_kind(send: &mut SendStream, kind: StreamKind) -> Result<(), CoreError> {
    send.write_all(&[kind as u8])
        .await
        .map_err(|err| CoreError::Network(format!("write stream kind failed: {err}")))
}

/// Reads the 1-byte [`StreamKind`] header from an accepted QUIC stream.
pub async fn read_stream_kind(recv: &mut RecvStream) -> Result<StreamKind, CoreError> {
    let mut tag = [0u8; 1];
    recv.read_exact(&mut tag)
        .await
        .map_err(|err| CoreError::Network(format!("read stream kind failed: {err}")))?;
    StreamKind::try_from(tag[0])
        .map_err(|bad| CoreError::Network(format!("unknown stream kind tag: {bad}")))
}

/// Serializes and writes a length-prefixed `postcard` frame onto a QUIC stream.
pub async fn write_frame<T: Serialize>(send: &mut SendStream, msg: &T) -> Result<(), CoreError> {
    let framed = encode_message(msg)?;
    send.write_all(&framed)
        .await
        .map_err(|err| CoreError::Network(format!("quinn write failed: {err}")))
}

/// Reads and deserializes a length-prefixed `postcard` frame from a QUIC stream.
pub async fn read_frame<T: DeserializeOwned>(
    recv: &mut RecvStream,
) -> Result<Option<T>, CoreError> {
    let mut len_buf = [0u8; 4];
    match recv.read_exact(&mut len_buf).await {
        Ok(()) => {}
        Err(quinn::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(err) => return Err(CoreError::Network(format!("quinn read len failed: {err}"))),
    }

    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(CoreError::Network(format!(
            "incoming frame too large ({len} > {MAX_FRAME_BYTES})"
        )));
    }

    let mut payload = vec![0u8; len];
    recv.read_exact(&mut payload)
        .await
        .map_err(|err| CoreError::Network(format!("quinn read payload failed: {err}")))?;
    let decoded = decode_message(&payload)?;
    Ok(Some(decoded))
}
