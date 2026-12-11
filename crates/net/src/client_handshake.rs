use std::sync::Arc;

use parking_lot::Mutex;
use quinn::{Connection, RecvStream, SendStream};
use vexel_core::CoreError;
use vexel_proto::{ControlMsg, PROTOCOL_VERSION, PeerId, StreamKind, hash_password};

use crate::framed_io::{read_frame, write_frame, write_stream_kind};
use crate::tls::identity_binding_payload;

/// Verified remote host metadata returned upon successful zero-trust handshake.
pub(crate) struct HandshakeOutcome {
    pub ctrl_send: SendStream,
    pub ctrl_recv: RecvStream,
    pub peer_id: String,
    pub display_name: String,
    pub screen_width: u32,
    pub screen_height: u32,
}

/// Runs TLS 1.3 cert-digest binding, Ed25519 verification, and password challenge-response.
pub(crate) async fn perform_handshake(
    conn: &Connection,
    expected_peer_id: Option<&PeerId>,
    password: Option<&str>,
    observed_digest: &Arc<Mutex<Option<[u8; 32]>>>,
) -> Result<HandshakeOutcome, CoreError> {
    let (mut ctrl_send, mut ctrl_recv) = conn
        .open_bi()
        .await
        .map_err(|err| CoreError::Network(err.to_string()))?;
    write_stream_kind(&mut ctrl_send, StreamKind::Control).await?;

    let Some(ControlMsg::Hello {
        protocol_version,
        identity,
        display_name,
        tls_cert_digest,
        nonce,
        signature,
    }) = read_frame::<ControlMsg>(&mut ctrl_recv).await?
    else {
        return Err(CoreError::Network("missing Hello from host".to_owned()));
    };

    if protocol_version != PROTOCOL_VERSION {
        return Err(CoreError::Network(format!(
            "unsupported protocol version {protocol_version}"
        )));
    }
    let observed = observed_digest
        .lock()
        .ok_or_else(|| CoreError::Network("missing observed TLS certificate".to_owned()))?;
    if observed != tls_cert_digest {
        return Err(CoreError::Network(
            "TLS certificate digest mismatch (potential MITM)".to_owned(),
        ));
    }
    let bind_payload = identity_binding_payload(protocol_version, &tls_cert_digest, &nonce);
    identity.verify(&bind_payload, &signature)?;

    if let Some(expected) = expected_peer_id
        && &identity.peer_id != expected
    {
        return Err(CoreError::Network(format!(
            "expected peer {expected}, connected to {}",
            identity.peer_id
        )));
    }

    let Some(ControlMsg::AuthChallenge {
        salt,
        require_password,
    }) = read_frame::<ControlMsg>(&mut ctrl_recv).await?
    else {
        return Err(CoreError::Network("missing AuthChallenge".to_owned()));
    };

    let digest = require_password.then(|| hash_password(password.unwrap_or(""), &salt));
    write_frame(
        &mut ctrl_send,
        &ControlMsg::AuthRequest {
            password_digest: digest,
        },
    )
    .await?;

    let Some(ControlMsg::AuthResult {
        accepted,
        reason,
        screen_width,
        screen_height,
    }) = read_frame::<ControlMsg>(&mut ctrl_recv).await?
    else {
        return Err(CoreError::Network("missing AuthResult".to_owned()));
    };
    if !accepted {
        return Err(CoreError::Network(
            reason.unwrap_or_else(|| "authentication rejected".to_owned()),
        ));
    }

    Ok(HandshakeOutcome {
        ctrl_send,
        ctrl_recv,
        peer_id: identity.peer_id.as_str().to_owned(),
        display_name,
        screen_width,
        screen_height,
    })
}
