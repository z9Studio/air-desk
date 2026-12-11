use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use quinn::{ClientConfig, ServerConfig, TransportConfig, VarInt};
use rcgen::CertifiedKey;
use rustls::DigitallySignedStruct;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, ring as rustls_ring, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use vexel_core::CoreError;

/// Ephemeral TLS 1.3 certificate material bound to a persistent Ed25519 [`vexel_proto::NodeIdentity`].
pub struct NodeTlsMaterial {
    pub cert_der: CertificateDer<'static>,
    pub cert_digest: [u8; 32],
    pub server_config: ServerConfig,
}

impl NodeTlsMaterial {
    /// Generates an ephemeral TLS 1.3 certificate and builds a tuned QUIC `ServerConfig`.
    pub fn generate() -> Result<Self, CoreError> {
        let CertifiedKey { cert, signing_key } =
            rcgen::generate_simple_self_signed(["vexel.peer".to_owned()])
                .map_err(|err| CoreError::Network(format!("cert generation failed: {err}")))?;

        let cert_der = cert.der().clone();
        let cert_digest = *blake3::hash(cert_der.as_ref()).as_bytes();
        let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(signing_key.serialize_der()));

        let mut server_crypto =
            rustls::ServerConfig::builder_with_provider(Arc::new(rustls_ring::default_provider()))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .map_err(|err| CoreError::Network(format!("tls13 config failed: {err}")))?
                .with_no_client_auth()
                .with_single_cert(vec![cert_der.clone()], key_der)
                .map_err(|err| CoreError::Network(format!("tls cert config failed: {err}")))?;

        server_crypto.alpn_protocols = vec![b"vexel-quic-1".to_vec()];

        let quic_server = quinn::crypto::rustls::QuicServerConfig::try_from(server_crypto)
            .map_err(|err| CoreError::Network(format!("quic server config failed: {err}")))?;

        let mut server_config = ServerConfig::with_crypto(Arc::new(quic_server));
        server_config.transport_config(Arc::new(build_transport_config()));

        Ok(Self {
            cert_der,
            cert_digest,
            server_config,
        })
    }
}

/// Builds a QUIC `TransportConfig` tuned for low-latency remote desktop streaming.
#[must_use]
pub fn build_transport_config() -> TransportConfig {
    let mut cfg = TransportConfig::default();
    cfg.keep_alive_interval(Some(Duration::from_secs(5)));
    if let Ok(idle) = Duration::from_secs(30).try_into() {
        cfg.max_idle_timeout(Some(idle));
    }
    cfg.datagram_receive_buffer_size(Some(2 * 1024 * 1024));
    cfg.datagram_send_buffer_size(2 * 1024 * 1024);
    cfg.max_concurrent_bidi_streams(VarInt::from_u32(64));
    cfg.max_concurrent_uni_streams(VarInt::from_u32(128));
    cfg
}

/// Shared slot holding the server's observed TLS 1.3 certificate BLAKE3 digest.
pub type ObservedCertDigest = Arc<Mutex<Option<[u8; 32]>>>;

/// Builds a fail-closed QUIC `ClientConfig` plus a handle capturing the peer's TLS cert digest.
pub fn build_client_config() -> Result<(ClientConfig, ObservedCertDigest), CoreError> {
    let observed_digest = Arc::new(Mutex::new(None));
    let verifier = Arc::new(CapturingPeerVerifier {
        observed_digest: Arc::clone(&observed_digest),
        algs: rustls_ring::default_provider().signature_verification_algorithms,
    });

    let mut client_crypto =
        rustls::ClientConfig::builder_with_provider(Arc::new(rustls_ring::default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|err| CoreError::Network(format!("tls13 client config failed: {err}")))?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth();

    client_crypto.alpn_protocols = vec![b"vexel-quic-1".to_vec()];

    let quic_client = quinn::crypto::rustls::QuicClientConfig::try_from(client_crypto)
        .map_err(|err| CoreError::Network(format!("quic client config failed: {err}")))?;

    let mut client_config = ClientConfig::new(Arc::new(quic_client));
    client_config.transport_config(Arc::new(build_transport_config()));

    Ok((client_config, observed_digest))
}

/// Constructs the exact byte payload signed by Ed25519 to bind TLS 1.3 cert to `PeerId`.
#[must_use]
pub fn identity_binding_payload(
    protocol_version: u16,
    tls_cert_digest: &[u8; 32],
    nonce: &[u8; 16],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(14 + 2 + 32 + 16);
    out.extend_from_slice(b"vexel-bind-v1:");
    out.extend_from_slice(&protocol_version.to_le_bytes());
    out.extend_from_slice(tls_cert_digest);
    out.extend_from_slice(nonce);
    out
}

#[derive(Debug)]
struct CapturingPeerVerifier {
    observed_digest: Arc<Mutex<Option<[u8; 32]>>>,
    algs: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for CapturingPeerVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let digest = *blake3::hash(end_entity.as_ref()).as_bytes();
        *self.observed_digest.lock() = Some(digest);
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::PeerIncompatible(
            rustls::PeerIncompatible::Tls12NotOffered,
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.algs.supported_schemes()
    }
}
