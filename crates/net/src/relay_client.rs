use std::net::SocketAddr;
use std::time::{SystemTime, UNIX_EPOCH};

use quinn::{Connection, Endpoint};
use vexel_core::CoreError;
use vexel_proto::{NodeIdentity, PeerId, RelayMsg, StreamKind};

use crate::framed_io::{read_frame, write_frame, write_stream_kind};
use crate::tls::build_client_config;

/// Signaling and fallback relay client connecting to a `vexel-relay` server over QUIC.
pub struct RelayClient {
    endpoint: Endpoint,
    relay_addr: SocketAddr,
}

impl RelayClient {
    /// Creates a QUIC client pointing at `relay_addr`.
    pub fn new(relay_addr: SocketAddr) -> Result<Self, CoreError> {
        let (client_cfg, _) = build_client_config()?;
        let bind_addr: SocketAddr = if relay_addr.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        }
        .parse()
        .map_err(|err| CoreError::Network(format!("bind parse error: {err}")))?;

        let mut endpoint = Endpoint::client(bind_addr)
            .map_err(|err| CoreError::Network(format!("relay client endpoint failed: {err}")))?;
        endpoint.set_default_client_config(client_cfg);
        Ok(Self {
            endpoint,
            relay_addr,
        })
    }

    /// Registers this host's signed [`PeerId`] and listen port with the relay server.
    pub async fn register(
        &self,
        identity: &NodeIdentity,
        listen_port: u16,
        display_name: &str,
    ) -> Result<String, CoreError> {
        let conn = self.connect_relay().await?;
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|err| CoreError::Network(err.to_string()))?;
        write_stream_kind(&mut send, StreamKind::Control).await?;

        let ts = now_epoch_secs();
        let payload = relay_register_payload(identity.peer_id(), listen_port, ts);
        let msg = RelayMsg::Register {
            identity: identity.public_identity(),
            listen_port,
            display_name: display_name.to_owned(),
            timestamp_secs: ts,
            signature: identity.sign(&payload),
        };
        write_frame(&mut send, &msg).await?;
        let _ = send.finish();

        match read_frame::<RelayMsg>(&mut recv).await? {
            Some(RelayMsg::RegisterAck {
                accepted: true,
                observed_ip,
            }) => Ok(observed_ip),
            Some(RelayMsg::RegisterAck {
                accepted: false, ..
            }) => Err(CoreError::Network("relay rejected registration".to_owned())),
            _ => Err(CoreError::Network(
                "unexpected response during relay registration".to_owned(),
            )),
        }
    }

    /// Queries the relay server for known direct addresses of `target`.
    pub async fn lookup(
        &self,
        target: &PeerId,
    ) -> Result<Option<(Vec<String>, String)>, CoreError> {
        let conn = self.connect_relay().await?;
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|err| CoreError::Network(err.to_string()))?;
        write_stream_kind(&mut send, StreamKind::Control).await?;
        write_frame(
            &mut send,
            &RelayMsg::Lookup {
                target: target.clone(),
            },
        )
        .await?;
        let _ = send.finish();

        match read_frame::<RelayMsg>(&mut recv).await? {
            Some(RelayMsg::LookupResponse {
                found: true,
                addrs,
                display_name,
            }) => Ok(Some((addrs, display_name.unwrap_or_default()))),
            _ => Ok(None),
        }
    }

    /// Opens an opaque byte-relay bi-stream through `vexel-relay` to `target`.
    pub async fn open_bridge_stream(
        &self,
        from: &PeerId,
        target: &PeerId,
        session_token: [u8; 16],
    ) -> Result<(quinn::SendStream, quinn::RecvStream), CoreError> {
        let conn = self.connect_relay().await?;
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|err| CoreError::Network(err.to_string()))?;
        write_stream_kind(&mut send, StreamKind::RelayTunnel).await?;
        write_frame(
            &mut send,
            &RelayMsg::BridgeRequest {
                from: from.clone(),
                target: target.clone(),
                session_token,
            },
        )
        .await?;

        match read_frame::<RelayMsg>(&mut recv).await? {
            Some(RelayMsg::BridgeReady { ok: true, .. }) => Ok((send, recv)),
            Some(RelayMsg::BridgeReady {
                ok: false, reason, ..
            }) => Err(CoreError::Network(
                reason.unwrap_or_else(|| "relay bridge refused".to_owned()),
            )),
            _ => Err(CoreError::Network(
                "unexpected relay bridge response".to_owned(),
            )),
        }
    }

    async fn connect_relay(&self) -> Result<Connection, CoreError> {
        self.endpoint
            .connect(self.relay_addr, "vexel.relay")
            .map_err(|err| CoreError::Network(format!("relay connect failed: {err}")))?
            .await
            .map_err(|err| CoreError::Network(format!("relay handshake failed: {err}")))
    }
}

/// Canonical payload signed by hosts when registering on a relay server.
#[must_use]
pub fn relay_register_payload(peer_id: &PeerId, listen_port: u16, timestamp_secs: i64) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(b"vexel-relay-reg-v1:");
    out.extend_from_slice(peer_id.as_str().as_bytes());
    out.extend_from_slice(&listen_port.to_le_bytes());
    out.extend_from_slice(&timestamp_secs.to_le_bytes());
    out
}

fn now_epoch_secs() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    )
    .unwrap_or(0)
}
