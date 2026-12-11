use std::fmt;

use ed25519_dalek::{Signature, Signer as _, SigningKey, Verifier as _, VerifyingKey};
use serde::{Deserialize, Serialize};
use thiserror::Error;

const CROCKFORD_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Errors raised during identity verification or wire serialization.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProtoError {
    #[error("crypto error: {0}")]
    Crypto(String),

    #[error("peer identity mismatch: expected {expected}, got {actual}")]
    PeerMismatch { expected: String, actual: String },

    #[error("invalid signature")]
    InvalidSignature,

    #[error("wire encoding error: {0}")]
    Wire(String),

    #[error("frame exceeds maximum size ({size} > {max})")]
    FrameTooLarge { size: usize, max: usize },
}

/// Human-readable Peer ID derived deterministically from an Ed25519 public key (`VX-XXXX-XXXX`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PeerId(String);

impl PeerId {
    /// Derives a canonical [`PeerId`] from a 32-byte Ed25519 verifying key.
    #[must_use]
    pub fn from_pubkey(pubkey: &[u8; 32]) -> Self {
        let digest = blake3::hash(pubkey);
        let bytes = digest.as_bytes();
        let mut chars = Vec::with_capacity(8);
        for &b in &bytes[..8] {
            let idx = usize::from(b & 0x1F);
            chars.push(char::from(CROCKFORD_ALPHABET[idx]));
        }
        let code: String = chars.into_iter().collect();
        Self(format!("VX-{}-{}", &code[..4], &code[4..8]))
    }

    /// Parses and normalizes a user-entered Peer ID.
    pub fn parse(raw: &str) -> Result<Self, ProtoError> {
        let cleaned: String = raw
            .trim()
            .to_ascii_uppercase()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        let body = cleaned.strip_prefix("VX").unwrap_or(&cleaned);
        if body.len() != 8 || !body.bytes().all(|b| CROCKFORD_ALPHABET.contains(&b)) {
            return Err(ProtoError::Crypto(format!(
                "invalid PeerId '{raw}', expected format VX-XXXX-XXXX"
            )));
        }
        Ok(Self(format!("VX-{}-{}", &body[..4], &body[4..8])))
    }

    /// Returns the canonical string form (`VX-XXXX-XXXX`).
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Public identity material exchanged during handshake and relay registration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicIdentity {
    pub peer_id: PeerId,
    pub pubkey: [u8; 32],
}

impl PublicIdentity {
    /// Verifies that `peer_id` matches `pubkey` and validates `signature` over `payload`.
    pub fn verify(&self, payload: &[u8], signature: &[u8]) -> Result<(), ProtoError> {
        let derived = PeerId::from_pubkey(&self.pubkey);
        if derived != self.peer_id {
            return Err(ProtoError::PeerMismatch {
                expected: derived.0,
                actual: self.peer_id.0.clone(),
            });
        }
        let sig_bytes: [u8; 64] = signature
            .try_into()
            .map_err(|_| ProtoError::InvalidSignature)?;
        let key = VerifyingKey::from_bytes(&self.pubkey)
            .map_err(|err| ProtoError::Crypto(err.to_string()))?;
        let sig = Signature::from_bytes(&sig_bytes);
        key.verify(payload, &sig)
            .map_err(|_| ProtoError::InvalidSignature)
    }
}

/// Persistent Ed25519 node identity used to sign TLS certificates and handshake challenges.
#[derive(Clone)]
pub struct NodeIdentity {
    signing_key: SigningKey,
    peer_id: PeerId,
}

impl NodeIdentity {
    /// Generates a fresh cryptographically random [`NodeIdentity`].
    pub fn generate() -> Result<Self, ProtoError> {
        let mut seed = [0u8; 32];
        getrandom::getrandom(&mut seed)
            .map_err(|err| ProtoError::Crypto(format!("rng failed: {err}")))?;
        Ok(Self::from_seed(&seed))
    }

    /// Reconstructs an identity from a 32-byte private seed.
    #[must_use]
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        let signing_key = SigningKey::from_bytes(seed);
        let pubkey = signing_key.verifying_key().to_bytes();
        let peer_id = PeerId::from_pubkey(&pubkey);
        Self {
            signing_key,
            peer_id,
        }
    }

    /// Parses a 64-character hex seed string.
    pub fn from_seed_hex(hex_str: &str) -> Result<Self, ProtoError> {
        let bytes = decode_hex_32(hex_str.trim())?;
        Ok(Self::from_seed(&bytes))
    }

    /// Exports the 32-byte seed as lowercase hex for encrypted/local config storage.
    #[must_use]
    pub fn seed_hex(&self) -> String {
        let mut out = String::with_capacity(64);
        for byte in self.signing_key.to_bytes() {
            use fmt::Write as _;
            let _ = write!(&mut out, "{byte:02x}");
        }
        out
    }

    /// Returns the derived [`PeerId`].
    #[must_use]
    pub fn peer_id(&self) -> &PeerId {
        &self.peer_id
    }

    /// Returns the public identity descriptor.
    #[must_use]
    pub fn public_identity(&self) -> PublicIdentity {
        PublicIdentity {
            peer_id: self.peer_id.clone(),
            pubkey: self.signing_key.verifying_key().to_bytes(),
        }
    }

    /// Signs arbitrary bytes using Ed25519.
    #[must_use]
    pub fn sign(&self, payload: &[u8]) -> Vec<u8> {
        self.signing_key.sign(payload).to_bytes().to_vec()
    }
}

impl fmt::Debug for NodeIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NodeIdentity")
            .field("peer_id", &self.peer_id)
            .finish_non_exhaustive()
    }
}

/// Computes a salted BLAKE3 password verifier.
#[must_use]
pub fn hash_password(password: &str, salt: &[u8; 16]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"vexel-pw-v1:");
    hasher.update(salt);
    hasher.update(password.as_bytes());
    *hasher.finalize().as_bytes()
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

fn decode_hex_32(input: &str) -> Result<[u8; 32], ProtoError> {
    if input.len() != 64 {
        return Err(ProtoError::Crypto("seed hex must be 64 chars".to_owned()));
    }
    let mut out = [0u8; 32];
    let (chunks, _) = input.as_bytes().as_chunks::<2>();
    for (i, chunk) in chunks.iter().enumerate() {
        let pair = std::str::from_utf8(chunk)
            .map_err(|_| ProtoError::Crypto("non-utf8 hex seed".to_owned()))?;
        out[i] = u8::from_str_radix(pair, 16)
            .map_err(|_| ProtoError::Crypto("invalid hex digit in seed".to_owned()))?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_identity_sign_verify_roundtrip() {
        let id = NodeIdentity::generate().expect("generate identity");
        let payload = b"tls-cert-binding";
        let sig = id.sign(payload);
        assert!(id.public_identity().verify(payload, &sig).is_ok());
        assert!(id.public_identity().verify(b"tampered", &sig).is_err());
    }

    #[test]
    fn test_peer_id_parse_normalizes() {
        let id = NodeIdentity::from_seed(&[7u8; 32]);
        let raw = id.peer_id().as_str().to_lowercase().replace('-', "");
        let parsed = PeerId::parse(&raw).expect("parse peer id");
        assert_eq!(&parsed, id.peer_id());
    }

    #[test]
    fn test_seed_hex_roundtrip() {
        let id = NodeIdentity::generate().expect("generate");
        let restored = NodeIdentity::from_seed_hex(&id.seed_hex()).expect("from hex");
        assert_eq!(id.peer_id(), restored.peer_id());
    }
}
