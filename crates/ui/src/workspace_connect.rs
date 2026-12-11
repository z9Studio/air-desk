use std::net::SocketAddr;

use gpui::{AppContext as _, Context};
use vexel_core::{ConnectionTransport, CoreError};
use vexel_net::{RelayClient, probe_quic_reachable};
use vexel_proto::PeerId;

use crate::remote_session::RemoteSessionView;
use crate::workspace_view::{ActiveSection, WorkspaceView};

impl WorkspaceView {
    /// Launches a local loopback QUIC session for instant self-testing.
    pub fn launch_loopback(&mut self, cx: &mut Context<'_, Self>) {
        let Some(ref host) = self.host else {
            self.show_toast("Local host listener is unavailable".to_owned(), cx);
            return;
        };
        let addr = SocketAddr::from(([127, 0, 0, 1], host.local_addr().port()));
        let pw = self.host_pin.clone().or_else(|| self.entered_password(cx));
        self.open_session(
            "Loopback Demo".to_owned(),
            addr,
            Some(self.identity.peer_id().clone()),
            pw,
            ConnectionTransport::Loopback,
            cx,
        );
    }

    pub fn connect_lan_peer(
        &mut self,
        peer_id: &str,
        alias: &str,
        addr_str: &str,
        cx: &mut Context<'_, Self>,
    ) {
        let Ok(addr) = addr_str.parse::<SocketAddr>() else {
            self.show_toast("Invalid LAN peer address".to_owned(), cx);
            return;
        };
        let password = self.entered_password(cx);
        let pid = PeerId::parse(peer_id).ok();
        self.save_peer_async(peer_id, alias, addr_str, cx);
        self.open_session(
            alias.to_owned(),
            addr,
            pid,
            password,
            ConnectionTransport::QuicLan,
            cx,
        );
    }

    pub fn connect_saved_peer(
        &mut self,
        peer_id: &str,
        alias: &str,
        endpoint: &str,
        cx: &mut Context<'_, Self>,
    ) {
        if let Ok(addr) = endpoint.parse::<SocketAddr>() {
            let password = self.entered_password(cx);
            let pid = PeerId::parse(peer_id).ok();
            self.open_session(
                alias.to_owned(),
                addr,
                pid,
                password,
                ConnectionTransport::QuicDirect,
                cx,
            );
        } else {
            self.target_input
                .update(cx, |s, cx| s.set_value(peer_id, cx));
            self.set_section(ActiveSection::Connect, cx);
        }
    }

    pub(crate) fn entered_password(&self, cx: &gpui::App) -> Option<String> {
        let p = self.password_input.read(cx).value().trim().to_owned();
        (!p.is_empty()).then_some(p)
    }

    /// Parses connect form input and initiates a QUIC connection via LAN, direct IP, or relay.
    pub fn submit_connect(&mut self, cx: &mut Context<'_, Self>) {
        let raw = self.target_input.read(cx).value().trim().to_owned();
        if raw.is_empty() || raw.eq_ignore_ascii_case("loopback") {
            self.launch_loopback(cx);
            return;
        }
        let password = self.entered_password(cx);
        let alias = self.alias_input.read(cx).value().trim().to_owned();

        if let Ok(addr) = raw.parse::<SocketAddr>() {
            let title = if alias.is_empty() {
                addr.to_string()
            } else {
                alias
            };
            self.open_session(
                title,
                addr,
                None,
                password,
                ConnectionTransport::QuicDirect,
                cx,
            );
            return;
        }

        if let Ok(peer_id) = PeerId::parse(&raw) {
            if let Some(lan) = self
                .lan_peers
                .iter()
                .find(|p| p.peer_id == peer_id.as_str())
                .cloned()
                && let Ok(addr) = lan.addr.parse::<SocketAddr>()
            {
                let label = if alias.is_empty() {
                    lan.display_name
                } else {
                    alias
                };
                self.save_peer_async(peer_id.as_str(), &label, &lan.addr, cx);
                self.open_session(
                    label,
                    addr,
                    Some(peer_id),
                    password,
                    ConnectionTransport::QuicLan,
                    cx,
                );
                return;
            }
            if let Some(saved) = self
                .peers
                .iter()
                .find(|p| p.peer_id == peer_id.as_str())
                .cloned()
                && let Ok(addr) = saved.endpoint.parse::<SocketAddr>()
            {
                let label = if alias.is_empty() { saved.alias } else { alias };
                self.open_session(
                    label,
                    addr,
                    Some(peer_id),
                    password,
                    ConnectionTransport::QuicDirect,
                    cx,
                );
                return;
            }
            if let Ok(relay_addr) = self.config.relay_addr.parse::<SocketAddr>() {
                self.lookup_relay_and_connect(relay_addr, peer_id, alias, password, cx);
                return;
            }
            self.show_toast(
                "Peer not found on LAN and no relay configured".to_owned(),
                cx,
            );
            return;
        }

        self.show_toast(
            "Enter a valid Peer ID (VX-XXXX-XXXX) or ip:port".to_owned(),
            cx,
        );
    }

    pub(crate) fn open_session(
        &mut self,
        title: String,
        addr: SocketAddr,
        expected_peer_id: Option<PeerId>,
        password: Option<String>,
        transport: ConnectionTransport,
        cx: &mut Context<'_, Self>,
    ) {
        let runtime = self.runtime.clone();
        let entity = cx.new(|cx| {
            RemoteSessionView::connect(
                title,
                addr,
                expected_peer_id,
                password,
                transport,
                &runtime,
                cx,
            )
        });
        let idx = self.sessions.len();
        self.sessions.push(entity);
        self.section = ActiveSection::Session(idx);
        cx.notify();
    }

    fn lookup_relay_and_connect(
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

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some((addr, name, transport)))) = rx.recv().await {
                let label = if alias.is_empty() { name } else { alias };
                let _ = this.update(cx, |view, cx| {
                    view.open_session(label, addr, Some(peer_id), password, transport, cx);
                });
            } else {
                let _ = this.update(cx, |view, cx| {
                    view.show_toast("Relay lookup did not find reachable peer".to_owned(), cx);
                });
            }
        })
        .detach();
    }
}
