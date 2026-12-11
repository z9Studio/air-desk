use std::collections::HashMap;
use std::sync::Arc;

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use parking_lot::RwLock;
use vexel_core::{CoreError, DiscoveredPeer};
use vexel_proto::PeerId;

const SERVICE_TYPE: &str = "_vexel._udp.local.";

/// Automatic zero-conf LAN peer discovery powered by mDNS/DNS-SD (`mdns-sd`).
pub struct LanDiscovery {
    daemon: ServiceDaemon,
    peers: Arc<RwLock<Vec<DiscoveredPeer>>>,
    own_peer_id: PeerId,
}

impl LanDiscovery {
    /// Starts advertising `own_peer_id` on `port` and browsing for other Vexel peers on LAN.
    pub fn start(
        own_peer_id: PeerId,
        display_name: &str,
        port: u16,
        on_change: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, CoreError> {
        let daemon = ServiceDaemon::new()
            .map_err(|err| CoreError::Network(format!("mdns daemon start failed: {err}")))?;

        let instance_name = format!("vexel-{}", own_peer_id.as_str());
        let host_name = format!("{}.local.", own_peer_id.as_str().to_lowercase());
        let props = [("peer_id", own_peer_id.as_str()), ("name", display_name)];

        let mut info = ServiceInfo::new(
            SERVICE_TYPE,
            &instance_name,
            &host_name,
            "",
            port,
            &props[..],
        )
        .map_err(|err| CoreError::Network(format!("mdns service info error: {err}")))?;
        info = info.enable_addr_auto();

        daemon
            .register(info)
            .map_err(|err| CoreError::Network(format!("mdns register failed: {err}")))?;

        let receiver = daemon
            .browse(SERVICE_TYPE)
            .map_err(|err| CoreError::Network(format!("mdns browse failed: {err}")))?;

        let peers = Arc::new(RwLock::new(Vec::new()));
        let peers_bg = Arc::clone(&peers);
        let self_id = own_peer_id.as_str().to_owned();

        std::thread::Builder::new()
            .name("vexel-mdns".to_owned())
            .spawn(move || {
                let mut map: HashMap<String, DiscoveredPeer> = HashMap::new();
                while let Ok(event) = receiver.recv() {
                    let changed = match event {
                        ServiceEvent::ServiceResolved(resolved) => {
                            let peer_id = resolved
                                .get_property_val_str("peer_id")
                                .unwrap_or_default()
                                .to_owned();
                            if peer_id.is_empty() || peer_id == self_id {
                                false
                            } else if let Some(ip) = resolved.get_addresses_v4().into_iter().next()
                            {
                                let display_name = resolved
                                    .get_property_val_str("name")
                                    .unwrap_or(&peer_id)
                                    .to_owned();
                                let addr = format!("{ip}:{}", resolved.get_port());
                                map.insert(
                                    resolved.get_fullname().to_owned(),
                                    DiscoveredPeer {
                                        peer_id,
                                        display_name,
                                        addr,
                                    },
                                );
                                true
                            } else {
                                false
                            }
                        }
                        ServiceEvent::ServiceRemoved(_, fullname) => {
                            map.remove(&fullname).is_some()
                        }
                        _ => false,
                    };

                    if changed {
                        let mut list: Vec<DiscoveredPeer> = map.values().cloned().collect();
                        list.sort_by(|a, b| a.display_name.cmp(&b.display_name));
                        *peers_bg.write() = list;
                        on_change();
                    }
                }
            })
            .map_err(|err| CoreError::Network(format!("mdns thread spawn failed: {err}")))?;

        Ok(Self {
            daemon,
            peers,
            own_peer_id,
        })
    }

    /// Returns a snapshot of currently visible LAN peers.
    #[must_use]
    pub fn peers(&self) -> Vec<DiscoveredPeer> {
        self.peers.read().clone()
    }

    /// Returns this node's [`PeerId`].
    #[must_use]
    pub fn own_peer_id(&self) -> &PeerId {
        &self.own_peer_id
    }
}

impl Drop for LanDiscovery {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}
