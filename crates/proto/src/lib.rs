//! Zero-trust Ed25519 identity, wire protocol framing, and stream schemas for Vexel.

pub mod framing;
pub mod identity;
pub mod wire;

pub use framing::{MAX_FRAME_BYTES, decode_message, encode_message};
pub use identity::{NodeIdentity, PeerId, ProtoError, PublicIdentity, hash_password};
pub use wire::{
    ClipboardMsg, ControlMsg, DirtyTile, FileEntry, FileMsg, InputMsg, KeyCode, MouseButton,
    PROTOCOL_VERSION, RelayMsg, StreamKind, VideoPacket,
};
