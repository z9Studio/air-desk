use serde::{Deserialize, Serialize};
use vexel_proto::PeerId;

use crate::CoreError;

/// Maximum allowed length for a peer label or alias.
pub const MAX_PEER_NAME_LEN: usize = 120;

/// Active transport path used by a remote session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionTransport {
    Loopback,
    QuicLan,
    QuicDirect,
    QuicRelay,
}

impl ConnectionTransport {
    /// Human-readable badge string for HUD and tab pills.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Loopback => "LOOPBACK",
            Self::QuicLan => "QUIC LAN",
            Self::QuicDirect => "QUIC P2P",
            Self::QuicRelay => "QUIC RELAY",
        }
    }
}

/// Persisted address-book peer record stored in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRecord {
    pub id: i64,
    pub peer_id: String,
    pub alias: String,
    pub endpoint: String,
    pub mac_addr: String,
    pub pinned: bool,
    pub last_connected_at: i64,
}

/// Validated input for creating or updating a [`PeerRecord`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPeer {
    pub peer_id: String,
    pub alias: String,
    pub endpoint: String,
    pub mac_addr: String,
}

impl NewPeer {
    /// Validates peer identifier, alias, and optional direct `host:port` endpoint.
    pub fn try_new(
        peer_id: impl Into<String>,
        alias: impl Into<String>,
        endpoint: impl Into<String>,
    ) -> Result<Self, CoreError> {
        let raw_id = peer_id.into();
        let trimmed_id = raw_id.trim();
        let canonical_id = if trimmed_id.eq_ignore_ascii_case("loopback") {
            "LOOPBACK".to_owned()
        } else {
            PeerId::parse(trimmed_id)?.as_str().to_owned()
        };

        let alias_trimmed = alias.into().trim().to_owned();
        let alias = if alias_trimmed.is_empty() {
            canonical_id.clone()
        } else if alias_trimmed.chars().count() > MAX_PEER_NAME_LEN {
            return Err(CoreError::Validation(format!(
                "peer alias exceeds {MAX_PEER_NAME_LEN} characters"
            )));
        } else {
            alias_trimmed
        };

        Ok(Self {
            peer_id: canonical_id,
            alias,
            endpoint: endpoint.into().trim().to_owned(),
            mac_addr: String::new(),
        })
    }

    /// Attaches a normalized Wake-on-LAN MAC address if valid.
    pub fn with_mac(mut self, raw_mac: &str) -> Result<Self, CoreError> {
        let trimmed = raw_mac.trim();
        if !trimmed.is_empty() {
            let parsed = crate::wol::parse_mac(trimmed)?;
            self.mac_addr = crate::wol::format_mac(parsed);
        }
        Ok(self)
    }
}

/// Peer discovered automatically over mDNS on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPeer {
    pub peer_id: String,
    pub display_name: String,
    pub addr: String,
}

/// Live telemetry reported by an active remote desktop session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SessionMetrics {
    pub fps: f32,
    pub rtt_ms: f32,
    pub mbps: f32,
    pub width: u32,
    pub height: u32,
    pub dirty_tiles_last: usize,
    pub transport: ConnectionTransport,
}

impl Default for SessionMetrics {
    fn default() -> Self {
        Self {
            fps: 0.0,
            rtt_ms: 0.0,
            mbps: 0.0,
            width: 0,
            height: 0,
            dirty_tiles_last: 0,
            transport: ConnectionTransport::QuicDirect,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vexel_proto::NodeIdentity;

    #[test]
    fn test_new_peer_accepts_valid_id() {
        let id = NodeIdentity::from_seed(&[3u8; 32]);
        let peer = NewPeer::try_new(id.peer_id().as_str(), "  Mac Studio ", "192.168.1.10:4242")
            .expect("valid peer");
        assert_eq!(peer.alias, "Mac Studio");
        assert_eq!(peer.peer_id, id.peer_id().as_str());
    }

    #[test]
    fn test_new_peer_rejects_invalid_id() {
        let res = NewPeer::try_new("bad-id", "Box", "");
        assert!(res.is_err());
    }
}
