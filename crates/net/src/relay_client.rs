use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use quinn::{Connection, Endpoint};
use tokio::sync::Notify;
use vexel_core::CoreError;
use vexel_proto::{NodeIdentity, PeerId, RelayMsg, StreamKind, random_bytes};

use crate::framed_io::{read_frame, write_frame, write_stream_kind};
use crate::relay_tunnel::{
    accept_and_bridge, await_bridge_ready, bind_loopback_udp, now_epoch_secs, send_signed_register,
    spawn_udp_bridge,
};
pub use crate::relay_tunnel::{
    relay_bridge_accept_payload, relay_bridge_request_payload, relay_register_payload,
};
use crate::tls::{ObservedCertDigest, build_client_config};

/// Signaling and fallback relay client connecting to a `vexel-relay` server over QUIC.
#[derive(Clone)]
pub struct RelayClient {
    endpoint: Endpoint,
    relay_addr: SocketAddr,
    observed_digest: ObservedCertDigest,
    pinned_cert: Arc<Mutex<Option<[u8; 32]>>>,
}

impl RelayClient {
    /// Creates a QUIC client pointing at `relay_addr` with TOFU TLS certificate pinning.
    pub fn new(relay_addr: SocketAddr) -> Result<Self, CoreError> {
        Self::new_pinned(relay_addr, None)
    }

    /// Creates a QUIC client pointing at `relay_addr` with an optional pre-pinned TLS BLAKE3 digest.
    pub fn new_pinned(
        relay_addr: SocketAddr,
        pinned_cert: Option<[u8; 32]>,
    ) -> Result<Self, CoreError> {
        let (client_cfg, observed_digest) = build_client_config()?;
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
            observed_digest,
            pinned_cert: Arc::new(Mutex::new(pinned_cert)),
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
        send_signed_register(&mut send, identity, listen_port, display_name).await?;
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

    /// Keeps host registration alive on a 45s heartbeat and accepts incoming relay bridge tunnels.
    pub async fn run_host_relay_loop(
        &self,
        identity: NodeIdentity,
        listen_port: u16,
        display_name: String,
        host_local_port: u16,
        shutdown: Arc<Notify>,
        handle: tokio::runtime::Handle,
    ) -> Result<(), CoreError> {
        let conn = self.connect_relay().await?;
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|err| CoreError::Network(err.to_string()))?;
        write_stream_kind(&mut send, StreamKind::Control).await?;
        send_signed_register(&mut send, &identity, listen_port, &display_name).await?;

        let mut heartbeat = tokio::time::interval(Duration::from_secs(45));
        heartbeat.tick().await;
        loop {
            tokio::select! {
                () = shutdown.notified() => break,
                _ = heartbeat.tick() => {
                    if send_signed_register(&mut send, &identity, listen_port, &display_name).await.is_err() {
                        break;
                    }
                }
                msg = read_frame::<RelayMsg>(&mut recv) => {
                    match msg {
                        Ok(Some(RelayMsg::BridgeIncoming { session_token, .. })) => {
                            let relay_addr = self.relay_addr;
                            let pinned = *self.pinned_cert.lock();
                            let id = identity.clone();
                            let rt = handle.clone();
                            handle.spawn(async move {
                                let _ = accept_and_bridge(
                                    relay_addr,
                                    pinned,
                                    &id,
                                    session_token,
                                    host_local_port,
                                    &rt,
                                )
                                .await;
                            });
                        }
                        Ok(Some(_)) => {}
                        Ok(None) | Err(_) => break,
                    }
                }
            }
        }
        Ok(())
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

    /// Opens a signed zero-knowledge relay tunnel and exposes it as a local loopback UDP proxy.
    pub async fn open_bridge_proxy(
        &self,
        identity: &NodeIdentity,
        target: &PeerId,
        handle: &tokio::runtime::Handle,
    ) -> Result<SocketAddr, CoreError> {
        let session_token = random_bytes::<16>()?;
        let (send, recv) = self
            .open_bridge_stream(identity, target, session_token)
            .await?;
        let (udp, proxy_addr) = bind_loopback_udp().await?;
        spawn_udp_bridge(send, recv, udp, None, handle);
        Ok(proxy_addr)
    }

    async fn open_bridge_stream(
        &self,
        identity: &NodeIdentity,
        target: &PeerId,
        session_token: [u8; 16],
    ) -> Result<(quinn::SendStream, quinn::RecvStream), CoreError> {
        let conn = self.connect_relay().await?;
        let (mut send, recv) = conn
            .open_bi()
            .await
            .map_err(|err| CoreError::Network(err.to_string()))?;
        write_stream_kind(&mut send, StreamKind::RelayTunnel).await?;
        let ts = now_epoch_secs();
        let payload = relay_bridge_request_payload(identity.peer_id(), target, &session_token, ts);
        write_frame(
            &mut send,
            &RelayMsg::BridgeRequest {
                identity: identity.public_identity(),
                target: target.clone(),
                session_token,
                timestamp_secs: ts,
                signature: identity.sign(&payload),
            },
        )
        .await?;
        await_bridge_ready(send, recv).await
    }

    pub(crate) async fn connect_relay(&self) -> Result<Connection, CoreError> {
        let fut = self
            .endpoint
            .connect(self.relay_addr, "vexel.relay")
            .map_err(|err| CoreError::Network(format!("relay connect failed: {err}")))?;
        let conn = tokio::time::timeout(Duration::from_secs(8), fut)
            .await
            .map_err(|_| CoreError::Network("relay connection timed out (8s)".to_owned()))?
            .map_err(|err| CoreError::Network(format!("relay handshake failed: {err}")))?;

        let observed = (*self.observed_digest.lock())
            .ok_or_else(|| CoreError::Network("missing observed relay certificate".to_owned()))?;
        let mut pin = self.pinned_cert.lock();
        if let Some(expected) = *pin {
            if expected != observed {
                conn.close(0u32.into(), b"cert mismatch");
                return Err(CoreError::Network(
                    "relay TLS certificate mismatch (potential MITM)".to_owned(),
                ));
            }
        } else {
            *pin = Some(observed);
        }
        Ok(conn)
    }
}
