use serde::{Deserialize, Serialize};

use crate::identity::{PeerId, PublicIdentity};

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
