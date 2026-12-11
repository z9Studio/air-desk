use std::net::SocketAddr;
use std::sync::Arc;

use vexel_core::VexelConfig;
use vexel_infra::AsyncRuntime;
use vexel_media::{EnigoInjector, NoopInjector, SyntheticCapturer, XcapCapturer};
use vexel_net::{HostConfig, HostServer, RelayClient};
use vexel_proto::NodeIdentity;

pub(crate) fn start_host_listener(
    config: &VexelConfig,
    identity: &NodeIdentity,
    runtime: &AsyncRuntime,
) -> Option<HostServer> {
    if !config.allow_incoming {
        return None;
    }
    let listen_addr: SocketAddr = format!("0.0.0.0:{}", config.listen_port).parse().ok()?;
    let file_root = dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
    let host_cfg = HostConfig {
        identity: identity.clone(),
        display_name: config.device_name.clone(),
        listen_addr,
        target_fps: config.target_fps,
        password_salt: None,
        password_hash: None,
        file_root,
        capturer_factory: Arc::new(|| match XcapCapturer::primary() {
            Ok(cap) => Ok(Box::new(cap)),
            Err(_) => Ok(Box::new(SyntheticCapturer::new(1280, 720))),
        }),
        injector_factory: Arc::new(|| match EnigoInjector::new() {
            Ok(inj) => Ok(Box::new(inj)),
            Err(_) => Ok(Box::new(NoopInjector)),
        }),
    };
    HostServer::start(host_cfg.clone(), &runtime.handle())
        .or_else(|_| {
            let mut fallback = host_cfg;
            fallback.listen_addr = SocketAddr::from(([127, 0, 0, 1], 0));
            HostServer::start(fallback, &runtime.handle())
        })
        .ok()
}

pub(crate) fn register_with_relay_if_configured(
    config: &VexelConfig,
    identity: &NodeIdentity,
    listen_port: u16,
    runtime: &AsyncRuntime,
) {
    let Ok(relay_addr) = config.relay_addr.parse::<SocketAddr>() else {
        return;
    };
    let id = identity.clone();
    let name = config.device_name.clone();
    runtime.spawn(async move {
        if let Ok(client) = RelayClient::new(relay_addr) {
            let _ = client.register(&id, listen_port, &name).await;
        }
    });
}
