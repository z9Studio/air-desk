use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use quinn::{RecvStream, SendStream};
use tokio::net::UdpSocket;
use vexel_core::CoreError;

use crate::framed_io::{read_frame, write_frame, write_stream_kind};
use crate::tls::build_client_config;
use vexel_proto::{NodeIdentity, PeerId, RelayMsg, StreamKind};

const MAX_UDP_DATAGRAM: usize = 65_535;
const BRIDGE_IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// Bridges a framed QUIC relay tunnel stream to a local UDP socket (`127.0.0.1`).
/// When `fixed_target` is `None`, learns the local peer address from the first incoming UDP packet.
pub(crate) fn spawn_udp_bridge(
    mut send: SendStream,
    mut recv: RecvStream,
    udp: Arc<UdpSocket>,
    fixed_target: Option<SocketAddr>,
    handle: &tokio::runtime::Handle,
) {
    let target_slot = Arc::new(Mutex::new(fixed_target));

    let udp_rx = Arc::clone(&udp);
    let slot_tx = Arc::clone(&target_slot);
    handle.spawn(async move {
        let mut udp_buf = vec![0u8; MAX_UDP_DATAGRAM];
        while let Ok(Ok((n, src))) =
            tokio::time::timeout(BRIDGE_IDLE_TIMEOUT, udp_rx.recv_from(&mut udp_buf)).await
        {
            {
                let mut slot = slot_tx.lock();
                if slot.is_none() {
                    *slot = Some(src);
                }
            }
            let Ok(n_u16) = u16::try_from(n) else {
                continue;
            };
            if send.write_all(&n_u16.to_le_bytes()).await.is_err()
                || send.write_all(&udp_buf[..n]).await.is_err()
            {
                break;
            }
        }
        let _ = send.finish();
    });

    handle.spawn(async move {
        let mut len_buf = [0u8; 2];
        while let Ok(Ok(())) =
            tokio::time::timeout(BRIDGE_IDLE_TIMEOUT, recv.read_exact(&mut len_buf)).await
        {
            let pkt_len = usize::from(u16::from_le_bytes(len_buf));
            let mut pkt = vec![0u8; pkt_len];
            if recv.read_exact(&mut pkt).await.is_err() {
                break;
            }
            let dst = *target_slot.lock();
            if let Some(addr) = dst {
                let _ = udp.send_to(&pkt, addr).await;
            }
        }
    });
}

/// Binds an ephemeral local loopback UDP socket for relay bridging.
pub(crate) async fn bind_loopback_udp() -> Result<(Arc<UdpSocket>, SocketAddr), CoreError> {
    let udp = UdpSocket::bind("127.0.0.1:0")
        .await
        .map_err(|err| CoreError::Network(format!("udp bridge bind failed: {err}")))?;
    let addr = udp
        .local_addr()
        .map_err(|err| CoreError::Network(err.to_string()))?;
    Ok((Arc::new(udp), addr))
}

pub(crate) async fn accept_and_bridge(
    relay_addr: SocketAddr,
    pinned_cert: Option<[u8; 32]>,
    identity: &NodeIdentity,
    session_token: [u8; 16],
    host_local_port: u16,
    handle: &tokio::runtime::Handle,
) -> Result<(), CoreError> {
    let client = crate::relay_client::RelayClient::new_pinned(relay_addr, pinned_cert)?;
    let conn = client.connect_relay().await?;
    let (mut send, recv) = conn
        .open_bi()
        .await
        .map_err(|err| CoreError::Network(err.to_string()))?;
    write_stream_kind(&mut send, StreamKind::RelayTunnel).await?;
    let ts = now_epoch_secs();
    let payload = relay_bridge_accept_payload(identity.peer_id(), &session_token, ts);
    write_frame(
        &mut send,
        &RelayMsg::BridgeAccept {
            identity: identity.public_identity(),
            session_token,
            timestamp_secs: ts,
            signature: identity.sign(&payload),
        },
    )
    .await?;
    let (send, recv) = await_bridge_ready(send, recv).await?;
    let (udp, _) = bind_loopback_udp().await?;
    let host_addr = SocketAddr::from(([127, 0, 0, 1], host_local_port));
    spawn_udp_bridge(send, recv, udp, Some(host_addr), handle);
    Ok(())
}

pub(crate) async fn await_bridge_ready(
    send: SendStream,
    mut recv: RecvStream,
) -> Result<(SendStream, RecvStream), CoreError> {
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

pub(crate) async fn send_signed_register(
    send: &mut SendStream,
    identity: &NodeIdentity,
    listen_port: u16,
    display_name: &str,
) -> Result<(), CoreError> {
    let ts = now_epoch_secs();
    let payload = relay_register_payload(identity.peer_id(), listen_port, ts);
    write_frame(
        send,
        &RelayMsg::Register {
            identity: identity.public_identity(),
            listen_port,
            display_name: display_name.to_owned(),
            timestamp_secs: ts,
            signature: identity.sign(&payload),
        },
    )
    .await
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

/// Canonical payload signed by a client requesting a relay bridge tunnel.
#[must_use]
pub fn relay_bridge_request_payload(
    from: &PeerId,
    target: &PeerId,
    session_token: &[u8; 16],
    timestamp_secs: i64,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(b"vexel-bridge-req-v1:");
    out.extend_from_slice(from.as_str().as_bytes());
    out.extend_from_slice(target.as_str().as_bytes());
    out.extend_from_slice(session_token);
    out.extend_from_slice(&timestamp_secs.to_le_bytes());
    out
}

/// Canonical payload signed by a host accepting a relay bridge tunnel.
#[must_use]
pub fn relay_bridge_accept_payload(
    identity: &PeerId,
    session_token: &[u8; 16],
    timestamp_secs: i64,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    out.extend_from_slice(b"vexel-bridge-acc-v1:");
    out.extend_from_slice(identity.as_str().as_bytes());
    out.extend_from_slice(session_token);
    out.extend_from_slice(&timestamp_secs.to_le_bytes());
    out
}

/// Probes whether a remote Vexel QUIC host is directly reachable over UDP within 1.2s.
pub async fn probe_quic_reachable(addr: SocketAddr) -> bool {
    let Ok((cfg, _)) = build_client_config() else {
        return false;
    };
    let bind: SocketAddr = if addr.is_ipv6() {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    }
    .parse()
    .unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], 0)));
    let Ok(mut ep) = quinn::Endpoint::client(bind) else {
        return false;
    };
    ep.set_default_client_config(cfg);
    let Ok(connecting) = ep.connect(addr, "vexel.peer") else {
        return false;
    };
    if let Ok(Ok(conn)) = tokio::time::timeout(Duration::from_millis(1200), connecting).await {
        conn.close(0u32.into(), b"probe");
        true
    } else {
        false
    }
}

pub(crate) fn now_epoch_secs() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    )
    .unwrap_or(0)
}

#[allow(dead_code)]
fn _check_tls(_: fn() -> Result<(quinn::ClientConfig, crate::tls::ObservedCertDigest), CoreError>) {
    let _ = build_client_config;
}
