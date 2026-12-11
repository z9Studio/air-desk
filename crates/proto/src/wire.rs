use serde::{Deserialize, Serialize};

use crate::identity::{PeerId, PublicIdentity};

/// Wire protocol version negotiated during QUIC handshake.
pub const PROTOCOL_VERSION: u16 = 1;

/// Multiplexed logical QUIC stream tag written as the first byte of each new stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum StreamKind {
    Control = 1,
    Video = 2,
    Input = 3,
    Clipboard = 4,
    FileTransfer = 5,
    RelayTunnel = 6,
}

impl TryFrom<u8> for StreamKind {
    type Error = u8;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::Control),
            2 => Ok(Self::Video),
            3 => Ok(Self::Input),
            4 => Ok(Self::Clipboard),
            5 => Ok(Self::FileTransfer),
            6 => Ok(Self::RelayTunnel),
            other => Err(other),
        }
    }
}

/// Control-plane messages exchanged on the primary reliable bidirectional stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlMsg {
    Hello {
        protocol_version: u16,
        identity: PublicIdentity,
        display_name: String,
        tls_cert_digest: [u8; 32],
        nonce: [u8; 16],
        signature: Vec<u8>,
    },
    AuthRequest {
        password_digest: Option<[u8; 32]>,
    },
    AuthChallenge {
        salt: [u8; 16],
        require_password: bool,
    },
    AuthResult {
        accepted: bool,
        reason: Option<String>,
        screen_width: u32,
        screen_height: u32,
    },
    RequestKeyframe,
    Ping {
        sent_us: u64,
    },
    Pong {
        sent_us: u64,
    },
    Disconnect {
        reason: String,
    },
}

/// Dirty 64x64 BGRA tile compressed with LZ4.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirtyTile {
    pub tx: u16,
    pub ty: u16,
    pub width: u16,
    pub height: u16,
    pub lz4_bgra: Vec<u8>,
}

/// Real-time screen video packet sent over QUIC datagrams or the video stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoPacket {
    Keyframe {
        seq: u64,
        timestamp_us: u64,
        width: u32,
        height: u32,
        lz4_bgra: Vec<u8>,
    },
    TileDelta {
        seq: u64,
        timestamp_us: u64,
        width: u32,
        height: u32,
        tiles: Vec<DirtyTile>,
    },
}

/// Mouse buttons supported by remote input injection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Cross-platform logical key code transmitted to host input injector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyCode {
    Character(String),
    Enter,
    Backspace,
    Tab,
    Escape,
    Space,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
    Control,
    Alt,
    Shift,
    Meta,
}

/// Remote mouse and keyboard events using normalized screen coordinates `[0.0, 1.0]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InputMsg {
    MouseMove { nx: f32, ny: f32 },
    MouseButton { button: MouseButton, down: bool },
    MouseWheel { dx: f32, dy: f32 },
    Key { code: KeyCode, down: bool },
    ReleaseAll,
}

/// Clipboard synchronization payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipboardMsg {
    Text {
        hash: [u8; 32],
        text: String,
    },
    Image {
        hash: [u8; 32],
        width: u32,
        height: u32,
        lz4_rgba: Vec<u8>,
    },
}

/// Directory item metadata returned by remote file browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_epoch_secs: i64,
}

/// Chunked file transfer and remote directory browsing messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileMsg {
    ListDir {
        path: String,
    },
    DirListing {
        path: String,
        entries: Vec<FileEntry>,
    },
    DownloadRequest {
        path: String,
    },
    UploadStart {
        remote_dir: String,
        file_name: String,
        total_bytes: u64,
        blake3_hex: String,
    },
    FileMeta {
        file_name: String,
        total_bytes: u64,
        blake3_hex: String,
    },
    FileChunk {
        offset: u64,
        data: Vec<u8>,
    },
    FileDone,
    Error {
        message: String,
    },
}

/// Signaling and zero-knowledge relay coordination messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RelayMsg {
    Register {
        identity: PublicIdentity,
        listen_port: u16,
        display_name: String,
        timestamp_secs: i64,
        signature: Vec<u8>,
    },
    RegisterAck {
        accepted: bool,
        observed_ip: String,
    },
    Lookup {
        target: PeerId,
    },
    LookupResponse {
        found: bool,
        addrs: Vec<String>,
        display_name: Option<String>,
    },
    BridgeRequest {
        identity: PublicIdentity,
        target: PeerId,
        session_token: [u8; 16],
        timestamp_secs: i64,
        signature: Vec<u8>,
    },
    BridgeAccept {
        identity: PublicIdentity,
        session_token: [u8; 16],
        timestamp_secs: i64,
        signature: Vec<u8>,
    },
    BridgeIncoming {
        from: PeerId,
        session_token: [u8; 16],
    },
    BridgeReady {
        ok: bool,
        reason: Option<String>,
    },
}
