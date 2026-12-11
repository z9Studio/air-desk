use std::fmt;

use crate::identity::ProtoError;

const CROCKFORD_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Generates `N` cryptographically random bytes.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], ProtoError> {
    let mut buf = [0u8; N];
    getrandom::getrandom(&mut buf)
        .map_err(|err| ProtoError::Crypto(format!("rng failed: {err}")))?;
    Ok(buf)
}

/// Generates a random 8-character Crockford access PIN (`XXXX-XXXX`).
pub fn generate_pin() -> Result<String, ProtoError> {
    let raw = random_bytes::<8>()?;
    let mut code = String::with_capacity(9);
    for (idx, b) in raw.iter().enumerate() {
        if idx == 4 {
            code.push('-');
        }
        code.push(char::from(CROCKFORD_ALPHABET[usize::from(b & 0x1F)]));
    }
    Ok(code)
}

/// Computes a key-stretched salted BLAKE3 password verifier.
#[must_use]
pub fn hash_password(password: &str, salt: &[u8; 16]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"vexel-pw-v2:");
    hasher.update(salt);
    hasher.update(password.as_bytes());
    let mut digest = *hasher.finalize().as_bytes();
    for round in 0..10_000u32 {
        let mut iter = blake3::Hasher::new();
        iter.update(&digest);
        iter.update(salt);
        iter.update(&round.to_le_bytes());
        digest = *iter.finalize().as_bytes();
    }
    digest
}

/// Constant-time comparison of two 32-byte digests.
#[must_use]
pub fn ct_eq_32(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Encodes `bytes` as lowercase hex.
#[must_use]
pub fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Decodes a fixed-size hex string into `N` bytes.
pub fn decode_hex<const N: usize>(input: &str) -> Result<[u8; N], ProtoError> {
    if input.len() != N * 2 {
        return Err(ProtoError::Crypto(format!("expected {} hex chars", N * 2)));
    }
    let mut out = [0u8; N];
    let (chunks, _) = input.as_bytes().as_chunks::<2>();
    for (i, chunk) in chunks.iter().enumerate() {
        let pair = std::str::from_utf8(chunk)
            .map_err(|_| ProtoError::Crypto("non-utf8 hex string".to_owned()))?;
        out[i] = u8::from_str_radix(pair, 16)
            .map_err(|_| ProtoError::Crypto("invalid hex digit".to_owned()))?;
    }
    Ok(out)
}
