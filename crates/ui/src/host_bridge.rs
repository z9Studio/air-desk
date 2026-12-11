use std::net::SocketAddr;
use std::sync::Arc;

use gpui::Context;
use rust_i18n::t;
use tokio::sync::Notify;
use vexel_core::{ConnectionTransport, CoreError, VexelConfig};
use vexel_infra::{AsyncRuntime, ConfigStore};
use vexel_media::{EnigoInjector, NoopInjector, SyntheticCapturer, XcapCapturer};
use vexel_net::{HostConfig, HostServer, RelayClient, probe_quic_reachable};
use vexel_proto::{NodeIdentity, PeerId, generate_pin, hash_password, random_bytes};

use crate::workspace_view::WorkspaceView;

pub(crate) struct HostStartOutcome {
    pub server: Option<HostServer>,
    pub access_pin: Option<String>,
}

pub(crate) fn start_host_listener(
    config: &VexelConfig,
    config_store: &ConfigStore,
    identity: &NodeIdentity,
    runtime: &AsyncRuntime,
) -> HostStartOutcome {
    if !config.allow_incoming {
        return HostStartOutcome {
            server: None,
            access_pin: None,
        };
    }
    let Some(listen_addr) = format!("0.0.0.0:{}", config.listen_port)
        .parse::<SocketAddr>()
        .ok()
    else {
        return HostStartOutcome {
            server: None,
            access_pin: None,
        };
    };

    let (salt, hash, ephemeral_pin) =
        if let Some((s, h)) = config_store.resolve_access_password(config) {
            (s, h, None)
        } else if let (Ok(pin), Ok(s)) = (generate_pin(), random_bytes::<16>()) {
            let h = hash_password(&pin, &s);
            (s, h, Some(pin))
        } else {
            return HostStartOutcome {
                server: None,
                access_pin: None,
            };
        };

    let file_root = dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
    let host_cfg = HostConfig {
        identity: identity.clone(),
        display_name: config.device_name.clone(),
        listen_addr,
        target_fps: config.target_fps,
        password_salt: Some(salt),
        password_hash: Some(hash),
        allow_keyboard_mouse: config.allow_keyboard_mouse,
        allow_clipboard: config.allow_clipboard,
        allow_audio: config.allow_audio,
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
    let server = HostServer::start(host_cfg.clone(), &runtime.handle())
        .or_else(|_| {
            let mut fallback = host_cfg;
            fallback.listen_addr = SocketAddr::from(([127, 0, 0, 1], 0));
            HostServer::start(fallback, &runtime.handle())
        })
        .ok();
    HostStartOutcome {
        access_pin: if server.is_some() {
            ephemeral_pin
        } else {
            None
        },
        server,
    }
}

pub(crate) fn start_relay_agent(
    config: &VexelConfig,
    identity: &NodeIdentity,
    listen_port: u16,
    runtime: &AsyncRuntime,
) -> Option<Arc<Notify>> {
    let Ok(relay_addr) = config.relay_addr.parse::<SocketAddr>() else {
        return None;
    };
    let shutdown = Arc::new(Notify::new());
    let stop_bg = Arc::clone(&shutdown);
    let id = identity.clone();
    let name = config.device_name.clone();
    let handle = runtime.handle();
    runtime.spawn(async move {
        if let Ok(client) = RelayClient::new(relay_addr) {
            let _ = client
                .run_host_relay_loop(id, listen_port, name, listen_port, stop_bg, handle)
                .await;
        }
    });
    Some(shutdown)
}

impl WorkspaceView {
    pub fn toggle_allow_incoming(&mut self, cx: &mut Context<'_, Self>) {
        self.config.allow_incoming = !self.config.allow_incoming;
        self.save_config_async();
        self.restart_host_and_relay();
        cx.notify();
    }

    pub fn toggle_keyboard_mouse(&mut self, cx: &mut Context<'_, Self>) {
        self.config.allow_keyboard_mouse = !self.config.allow_keyboard_mouse;
        self.save_config_async();
        self.sync_host_permissions();
        cx.notify();
    }

    pub fn toggle_clipboard_perm(&mut self, cx: &mut Context<'_, Self>) {
        self.config.allow_clipboard = !self.config.allow_clipboard;
        self.save_config_async();
        self.sync_host_permissions();
        cx.notify();
    }

    pub fn toggle_audio_perm(&mut self, cx: &mut Context<'_, Self>) {
        self.config.allow_audio = !self.config.allow_audio;
        self.save_config_async();
        self.sync_host_permissions();
        cx.notify();
    }

    fn sync_host_permissions(&self) {
        if let Some(ref host) = self.host {
            host.set_permissions(
                self.config.allow_keyboard_mouse,
                self.config.allow_clipboard,
                self.config.allow_audio,
            );
        }
    }

    pub fn save_settings(&mut self, cx: &mut Context<'_, Self>) {
        self.config.relay_addr = self.relay_input.read(cx).value().trim().to_owned();
        let new_pw = self.settings_password_input.read(cx).value().to_owned();
        if !new_pw.trim().is_empty()
            && let Err(err) = self
                .config_store
                .set_access_password(&mut self.config, &new_pw)
        {
            self.show_toast(err.to_string(), cx);
            return;
        }
        self.save_config_async();
        self.restart_host_and_relay();
        self.show_toast(t!("settings.saved_toast").into_owned(), cx);
    }

    pub(crate) fn restart_host_and_relay(&mut self) {
        if let Some(stop) = self.relay_stop.take() {
            stop.notify_waiters();
        }
        drop(self.host.take());
        let host_out = start_host_listener(
            &self.config,
            &self.config_store,
            &self.identity,
            &self.runtime,
        );
        let listen_port = host_out
            .server
            .as_ref()
            .map_or(self.config.listen_port, |h| h.local_addr().port());
        self.host = host_out.server;
        self.host_pin = host_out.access_pin;
        self.relay_stop =
            start_relay_agent(&self.config, &self.identity, listen_port, &self.runtime);
    }

    pub(crate) fn lookup_relay_and_connect(
        &mut self,
        relay_addr: SocketAddr,
        peer_id: PeerId,
        alias: String,
        password: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        let (tx, rx) = async_channel::bounded(1);
        let pid = peer_id.clone();
        let own_id = self.identity.clone();
        let rt_handle = self.runtime.handle();
        self.runtime.spawn(async move {
            let res: Result<Option<(SocketAddr, String, ConnectionTransport)>, CoreError> = async {
                let client = RelayClient::new(relay_addr)?;
                let Some((addrs, name)) = client.lookup(&pid).await? else {
                    return Ok(None);
                };
                if let Some(first) = addrs.first()
                    && let Ok(direct) = first.parse::<SocketAddr>()
                    && probe_quic_reachable(direct).await
                {
                    return Ok(Some((direct, name, ConnectionTransport::QuicDirect)));
                }
                let proxy = client.open_bridge_proxy(&own_id, &pid, &rt_handle).await?;
                Ok(Some((proxy, name, ConnectionTransport::QuicRelay)))
            }
            .await;
            let _ = tx.send(res).await;
        });

        cx.spawn(async move |this, cx| match rx.recv().await {
            Ok(Ok(Some((addr, name, transport)))) => {
                let label = if alias.is_empty() { name } else { alias };
                let _ = this.update(cx, |v, cx| {
                    v.open_session(label, addr, Some(peer_id), password, transport, cx);
                });
            }
            _ => {
                let _ = this.update(cx, |v, cx| {
                    v.show_toast("Relay lookup did not find reachable peer".to_owned(), cx);
                });
            }
        })
        .detach();
    }
}
