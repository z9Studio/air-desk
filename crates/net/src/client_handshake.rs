use std::sync::Arc;

use parking_lot::Mutex;
use quinn::{Connection, RecvStream, SendStream};
use vexel_core::CoreError;
use vexel_proto::{
    ControlMsg, NodeIdentity, PROTOCOL_VERSION, PeerId, StreamKind, hash_password,
    identity::ct_eq_32,
};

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

pub(crate) async fn authenticate_host_client(
    ctrl_send: &mut SendStream,
    ctrl_recv: &mut RecvStream,
    tls_cert_digest: [u8; 32],
    identity: &NodeIdentity,
    display_name: &str,
    password_salt: Option<[u8; 16]>,
    password_hash: Option<[u8; 32]>,
) -> Result<(), CoreError> {
    let mut nonce = [0u8; 16];
    getrandom::getrandom(&mut nonce).map_err(|err| CoreError::Network(err.to_string()))?;
    let payload = identity_binding_payload(PROTOCOL_VERSION, &tls_cert_digest, &nonce);
    let hello = ControlMsg::Hello {
        protocol_version: PROTOCOL_VERSION,
        identity: identity.public_identity(),
        display_name: display_name.to_owned(),
        tls_cert_digest,
        nonce,
        signature: identity.sign(&payload),
    };
    write_frame(ctrl_send, &hello).await?;

    let salt = password_salt.unwrap_or([0u8; 16]);
    write_frame(
        ctrl_send,
        &ControlMsg::AuthChallenge {
            salt,
            require_password: password_hash.is_some(),
        },
    )
    .await?;

    let auth_ok = match read_frame::<ControlMsg>(ctrl_recv).await? {
        Some(ControlMsg::AuthRequest { password_digest }) => {
            match (password_hash, password_digest) {
                (None, _) => true,
                (Some(expected), Some(got)) => ct_eq_32(&expected, &got),
                (Some(_), None) => false,
            }
        }
        _ => false,
    };

    if !auth_ok {
        write_frame(
            ctrl_send,
            &ControlMsg::AuthResult {
                accepted: false,
                reason: Some("invalid access password".to_owned()),
                screen_width: 0,
                screen_height: 0,
            },
        )
        .await?;
        return Err(CoreError::Network("authentication failed".to_owned()));
    }
    Ok(())
}
