use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::RwLock;
use quinn::{RecvStream, SendStream};
use tokio::sync::{mpsc, oneshot};
use vexel_net::framed_io::write_frame;
use vexel_net::relay_client::{relay_bridge_accept_payload, relay_bridge_request_payload};
use vexel_proto::{PeerId, RelayMsg};

const MAX_BRIDGES: usize = 512;

#[derive(Clone)]
pub(crate) struct RegisteredPeer {
    pub addrs: Vec<String>,
    pub display_name: String,
    pub last_seen: std::time::Instant,
    pub notify: mpsc::UnboundedSender<RelayMsg>,
}

pub(crate) struct PendingBridge {
    pub expected_target: PeerId,
    pub tx: oneshot::Sender<(SendStream, RecvStream)>,
}

#[derive(Default)]
pub(crate) struct RelayState {
    pub peers: RwLock<HashMap<PeerId, RegisteredPeer>>,
    pub bridges: RwLock<HashMap<[u8; 16], PendingBridge>>,
}

pub(crate) async fn handle_bridge(
    msg: RelayMsg,
    send: SendStream,
    recv: RecvStream,
    state: &RelayState,
) {
    match msg {
        RelayMsg::BridgeRequest {
            identity,
            target,
            session_token,
            timestamp_secs,
            signature,
        } => {
            handle_bridge_request(
                identity,
                target,
                session_token,
                timestamp_secs,
                signature,
                send,
                recv,
                state,
            )
            .await;
        }
        RelayMsg::BridgeAccept {
            identity,
            session_token,
            timestamp_secs,
            signature,
        } => {
            handle_bridge_accept(
                identity,
                session_token,
                timestamp_secs,
                signature,
                send,
                recv,
                state,
            )
            .await;
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_bridge_request(
    identity: vexel_proto::PublicIdentity,
    target: PeerId,
    session_token: [u8; 16],
    timestamp_secs: i64,
    signature: Vec<u8>,
    mut send: SendStream,
    recv: RecvStream,
    state: &RelayState,
) {
    let fresh = (now_epoch_secs() - timestamp_secs).abs() <= 300;
    let payload =
        relay_bridge_request_payload(&identity.peer_id, &target, &session_token, timestamp_secs);
    if !fresh || identity.verify(&payload, &signature).is_err() {
        send_bridge_err(&mut send, "invalid bridge request signature").await;
        return;
    }
    let target_notify = state.peers.read().get(&target).map(|p| p.notify.clone());
    let Some(notify) = target_notify else {
        send_bridge_err(&mut send, "target peer offline on relay").await;
        return;
    };
    let (tx, rx) = oneshot::channel();
    let inserted = {
        let mut bridges = state.bridges.write();
        if bridges.len() >= MAX_BRIDGES {
            false
        } else {
            bridges.insert(
                session_token,
                PendingBridge {
                    expected_target: target,
                    tx,
                },
            );
            true
        }
    };
    if !inserted {
        send_bridge_err(&mut send, "relay bridge capacity reached").await;
        return;
    }
    let _ = notify.send(RelayMsg::BridgeIncoming {
        from: identity.peer_id,
        session_token,
    });
    if let Ok(Ok((peer_send, peer_recv))) = tokio::time::timeout(Duration::from_secs(15), rx).await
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
        send_bridge_err(&mut send, "bridge timed out").await;
    }
}

async fn handle_bridge_accept(
    identity: vexel_proto::PublicIdentity,
    session_token: [u8; 16],
    timestamp_secs: i64,
    signature: Vec<u8>,
    mut send: SendStream,
    recv: RecvStream,
    state: &RelayState,
) {
    let fresh = (now_epoch_secs() - timestamp_secs).abs() <= 300;
    let payload = relay_bridge_accept_payload(&identity.peer_id, &session_token, timestamp_secs);
    if !fresh || identity.verify(&payload, &signature).is_err() {
        send_bridge_err(&mut send, "invalid bridge accept signature").await;
        return;
    }
    let waiter = {
        let mut bridges = state.bridges.write();
        if bridges
            .get(&session_token)
            .is_some_and(|p| p.expected_target == identity.peer_id)
        {
            bridges.remove(&session_token)
        } else {
            None
        }
    };
    if let Some(pending) = waiter {
        let _ = write_frame(
            &mut send,
            &RelayMsg::BridgeReady {
                ok: true,
                reason: None,
            },
        )
        .await;
        let _ = pending.tx.send((send, recv));
    } else {
        send_bridge_err(&mut send, "unknown or unauthorized bridge token").await;
    }
}

async fn send_bridge_err(send: &mut SendStream, msg: &str) {
    let _ = write_frame(
        send,
        &RelayMsg::BridgeReady {
            ok: false,
            reason: Some(msg.to_owned()),
        },
    )
    .await;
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

pub(crate) fn now_epoch_secs() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    )
    .unwrap_or(0)
}
