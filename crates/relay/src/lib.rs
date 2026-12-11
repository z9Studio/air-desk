//! Standalone zero-knowledge QUIC signaling and relay server for Vexel.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::RwLock;
use quinn::{Connection, Endpoint, RecvStream, SendStream};
use tokio::sync::oneshot;
use vexel_net::framed_io::{read_frame, read_stream_kind, write_frame};
use vexel_net::relay_client::relay_register_payload;
use vexel_net::tls::NodeTlsMaterial;
use vexel_proto::{PeerId, RelayMsg, StreamKind};

#[derive(Clone)]
struct RegisteredPeer {
    addrs: Vec<String>,
    display_name: String,
    last_seen: Instant,
}

type PendingBridge = oneshot::Sender<(SendStream, RecvStream)>;

#[derive(Default)]
struct RelayState {
    peers: RwLock<HashMap<PeerId, RegisteredPeer>>,
    bridges: RwLock<HashMap<[u8; 16], PendingBridge>>,
}

/// Runs the `vexel-relay` QUIC signaling + relay server until cancelled.
pub async fn run_relay_server(bind_addr: SocketAddr) -> anyhow::Result<()> {
    let tls = NodeTlsMaterial::generate()?;
    let endpoint = Endpoint::server(tls.server_config, bind_addr)?;
    let local = endpoint.local_addr()?;
    tracing::info!(%local, "vexel-relay listening");

    let state = Arc::new(RelayState::default());

    let state_gc = Arc::clone(&state);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(30));
        loop {
            tick.tick().await;
            let cutoff = Duration::from_secs(120);
            state_gc
                .peers
                .write()
                .retain(|_, p| p.last_seen.elapsed() < cutoff);
        }
    });

    while let Some(incoming) = endpoint.accept().await {
        let state = Arc::clone(&state);
        tokio::spawn(async move {
            if let Ok(conn) = incoming.await
                && let Err(err) = handle_relay_conn(conn, state).await
            {
                tracing::debug!(%err, "relay client closed");
            }
        });
    }

    Ok(())
}

async fn handle_relay_conn(conn: Connection, state: Arc<RelayState>) -> anyhow::Result<()> {
    let remote_ip = conn.remote_address().ip();
    while let Ok((mut send, mut recv)) = conn.accept_bi().await {
        let kind = read_stream_kind(&mut recv).await?;
        let state = Arc::clone(&state);
        tokio::spawn(async move {
            match kind {
                StreamKind::Control => {
                    if let Ok(Some(msg)) = read_frame::<RelayMsg>(&mut recv).await {
                        handle_signaling(msg, remote_ip, &mut send, &state).await;
                    }
                }
                StreamKind::RelayTunnel => {
                    if let Ok(Some(msg)) = read_frame::<RelayMsg>(&mut recv).await {
                        handle_bridge(msg, send, recv, &state).await;
                    }
                }
                _ => {}
            }
        });
    }
    Ok(())
}

async fn handle_signaling(
    msg: RelayMsg,
    remote_ip: std::net::IpAddr,
    send: &mut SendStream,
    state: &RelayState,
) {
    match msg {
        RelayMsg::Register {
            identity,
            listen_port,
            display_name,
            timestamp_secs,
            signature,
        } => {
            let now_secs = i64::try_from(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            )
            .unwrap_or(0);
            let fresh = (now_secs - timestamp_secs).abs() <= 300;
            let payload = relay_register_payload(&identity.peer_id, listen_port, timestamp_secs);
            let accepted = fresh && identity.verify(&payload, &signature).is_ok();
            if accepted {
                let observed = format!("{remote_ip}:{listen_port}");
                state.peers.write().insert(
                    identity.peer_id,
                    RegisteredPeer {
                        addrs: vec![observed],
                        display_name,
                        last_seen: Instant::now(),
                    },
                );
            }
            let _ = write_frame(
                send,
                &RelayMsg::RegisterAck {
                    accepted,
                    observed_ip: remote_ip.to_string(),
                },
            )
            .await;
        }
        RelayMsg::Lookup { target } => {
            let found_peer = state.peers.read().get(&target).cloned();
            let resp = match found_peer {
                Some(p) => RelayMsg::LookupResponse {
                    found: true,
                    addrs: p.addrs,
                    display_name: Some(p.display_name),
                },
                None => RelayMsg::LookupResponse {
                    found: false,
                    addrs: Vec::new(),
                    display_name: None,
                },
            };
            let _ = write_frame(send, &resp).await;
        }
        _ => {}
    }
}

async fn handle_bridge(msg: RelayMsg, mut send: SendStream, recv: RecvStream, state: &RelayState) {
    match msg {
        RelayMsg::BridgeRequest { session_token, .. } => {
            let (tx, rx) = oneshot::channel();
            state.bridges.write().insert(session_token, tx);
            if let Ok(Ok((peer_send, peer_recv))) =
                tokio::time::timeout(Duration::from_secs(15), rx).await
            {
                let _ = write_frame(
                    &mut send,
                    &RelayMsg::BridgeReady {
                        ok: true,
                        reason: None,
                    },
                )
                .await;
                let _ = pump_bidirectional(send, recv, peer_send, peer_recv).await;
            } else {
                state.bridges.write().remove(&session_token);
                let _ = write_frame(
                    &mut send,
                    &RelayMsg::BridgeReady {
                        ok: false,
                        reason: Some("bridge timed out".to_owned()),
                    },
                )
                .await;
            }
        }
        RelayMsg::BridgeAccept { session_token } => {
            let waiter = state.bridges.write().remove(&session_token);
            if let Some(tx) = waiter {
                let _ = write_frame(
                    &mut send,
                    &RelayMsg::BridgeReady {
                        ok: true,
                        reason: None,
                    },
                )
                .await;
                let _ = tx.send((send, recv));
            } else {
                let _ = write_frame(
                    &mut send,
                    &RelayMsg::BridgeReady {
                        ok: false,
                        reason: Some("unknown bridge token".to_owned()),
                    },
                )
                .await;
            }
        }
        _ => {}
    }
}

async fn pump_bidirectional(
    mut a_send: SendStream,
    mut a_recv: RecvStream,
    mut b_send: SendStream,
    mut b_recv: RecvStream,
) -> std::io::Result<()> {
    let a_to_b = tokio::io::copy(&mut a_recv, &mut b_send);
    let b_to_a = tokio::io::copy(&mut b_recv, &mut a_send);
    let _ = tokio::try_join!(a_to_b, b_to_a);
    Ok(())
}
