//! Standalone zero-knowledge QUIC signaling and relay server for Vexel.

mod bridge;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use quinn::{Connection, Endpoint, RecvStream, SendStream};
use tokio::sync::mpsc;
use vexel_net::framed_io::{read_frame, read_stream_kind, write_frame};
use vexel_net::relay_client::relay_register_payload;
use vexel_net::tls::NodeTlsMaterial;
use vexel_proto::{RelayMsg, StreamKind};

use crate::bridge::{RegisteredPeer, RelayState, handle_bridge, now_epoch_secs};

const MAX_PEERS: usize = 4096;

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
    while let Ok((send, mut recv)) = conn.accept_bi().await {
        let kind = read_stream_kind(&mut recv).await?;
        let state = Arc::clone(&state);
        tokio::spawn(async move {
            match kind {
                StreamKind::Control => handle_control_stream(remote_ip, send, recv, &state).await,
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

async fn handle_control_stream(
    remote_ip: std::net::IpAddr,
    mut send: SendStream,
    mut recv: RecvStream,
    state: &RelayState,
) {
    let (push_tx, mut push_rx) = mpsc::unbounded_channel();
    loop {
        tokio::select! {
            res = read_frame::<RelayMsg>(&mut recv) => {
                let Ok(Some(msg)) = res else { break; };
                handle_signaling(msg, remote_ip, &mut send, &push_tx, state).await;
            }
            Some(outbound) = push_rx.recv() => {
                if write_frame(&mut send, &outbound).await.is_err() {
                    break;
                }
            }
        }
    }
}

async fn handle_signaling(
    msg: RelayMsg,
    remote_ip: std::net::IpAddr,
    send: &mut SendStream,
    push_tx: &mpsc::UnboundedSender<RelayMsg>,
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
            let fresh = (now_epoch_secs() - timestamp_secs).abs() <= 300;
            let payload = relay_register_payload(&identity.peer_id, listen_port, timestamp_secs);
            let mut accepted = fresh && identity.verify(&payload, &signature).is_ok();
            if accepted {
                let mut peers = state.peers.write();
                if peers.len() >= MAX_PEERS && !peers.contains_key(&identity.peer_id) {
                    accepted = false;
                } else {
                    let observed = format!("{remote_ip}:{listen_port}");
                    peers.insert(
                        identity.peer_id,
                        RegisteredPeer {
                            addrs: vec![observed],
                            display_name,
                            last_seen: Instant::now(),
                            notify: push_tx.clone(),
                        },
                    );
                }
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
