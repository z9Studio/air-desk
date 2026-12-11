//! QUIC multi-stream transport, Ed25519 TLS 1.3 verification, mDNS LAN discovery, and relay client.

pub mod client_files;
pub mod client_handshake;
pub mod client_types;
pub mod discovery;
pub mod file_handler;
pub mod framed_io;
pub mod host_loops;
pub mod relay_client;
pub mod relay_tunnel;
pub mod session_client;
pub mod session_host;
pub mod tls;
pub mod video_rx;

pub use client_types::{ClientEvent, ClientHandle, RemoteFrame};
pub use discovery::LanDiscovery;
pub use relay_client::RelayClient;
pub use relay_tunnel::probe_quic_reachable;
pub use session_client::RemoteClient;
pub use session_host::{HostConfig, HostServer};
pub use tls::{
    NodeTlsMaterial, build_client_config, build_transport_config, identity_binding_payload,
};
