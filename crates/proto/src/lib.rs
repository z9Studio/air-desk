//! Zero-trust Ed25519 identity, wire protocol framing, and stream schemas for Vexel.

pub mod crypto;
pub mod framing;
pub mod identity;
pub mod relay_wire;
pub mod wire;

pub use crypto::{ct_eq_32, decode_hex, encode_hex, generate_pin, hash_password, random_bytes};
pub use framing::{MAX_FRAME_BYTES, decode_message, encode_message};
pub use identity::{NodeIdentity, PeerId, ProtoError, PublicIdentity};
pub use wire::{
    AudioPacket, ClipboardMsg, ControlMsg, DirtyTile, FileEntry, FileMsg, InputMsg, KeyCode,
    MonitorInfo, MouseButton, PROTOCOL_VERSION, RelayMsg, StreamKind, VideoPacket,
};
