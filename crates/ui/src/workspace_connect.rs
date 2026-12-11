use std::net::SocketAddr;
use std::time::Duration;

use gpui::{AppContext as _, Context};
use vexel_core::{ConnectionTransport, CoreError, NewPeer, fuzzy_filter};
use vexel_net::RelayClient;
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
        self.open_session(
            "Loopback Demo".to_owned(),
            addr,
            Some(self.identity.peer_id().clone()),
            None,
            ConnectionTransport::Loopback,
            cx,
        );
    }

    /// Parses connect form input and initiates a QUIC connection via LAN, direct IP, or relay.
    pub fn submit_connect(&mut self, cx: &mut Context<'_, Self>) {
        let raw = self.target_input.read(cx).value().trim().to_owned();
        if raw.is_empty() || raw.eq_ignore_ascii_case("loopback") {
            self.launch_loopback(cx);
            return;
        }
        let password = {
            let p = self.password_input.read(cx).value().trim().to_owned();
            (!p.is_empty()).then_some(p)
        };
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
        self.runtime.spawn(async move {
            let res = async {
                let client = RelayClient::new(relay_addr)?;
                client.lookup(&pid).await
            }
            .await;
            let _ = tx.send(res).await;
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some((addrs, name)))) = rx.recv().await
                && let Some(first) = addrs.first()
                && let Ok(addr) = first.parse::<SocketAddr>()
            {
                let label = if alias.is_empty() { name } else { alias };
                let _ = this.update(cx, |view, cx| {
                    view.open_session(
                        label,
                        addr,
                        Some(peer_id),
                        password,
                        ConnectionTransport::QuicDirect,
                        cx,
                    );
                });
            } else {
                let _ = this.update(cx, |view, cx| {
                    view.show_toast("Relay lookup did not find peer".to_owned(), cx);
                });
            }
        })
        .detach();
    }

    pub(crate) fn save_peer_async(
        &mut self,
        peer_id: &str,
        alias: &str,
        endpoint: &str,
        cx: &mut Context<'_, Self>,
    ) {
        let Ok(new_peer) = NewPeer::try_new(peer_id, alias, endpoint) else {
            return;
        };
        let db = self.db.clone();
        self.spawn_db_task(
            cx,
            move || db.upsert_peer(&new_peer),
            |view, saved, cx| {
                if let Some(existing) = view.peers.iter_mut().find(|p| p.peer_id == saved.peer_id) {
                    *existing = saved;
                } else {
                    view.peers.insert(0, saved);
                }
                view.recompute_filter();
                cx.notify();
            },
        );
    }

    pub(crate) fn refresh_peers(&mut self, cx: &mut Context<'_, Self>) {
        let db = self.db.clone();
        self.spawn_db_task(
            cx,
            move || db.list_peers(),
            |view, peers, cx| {
                view.peers = peers;
                view.recompute_filter();
                cx.notify();
            },
        );
    }

    pub(crate) fn recompute_filter(&mut self) {
        self.filtered_peers = fuzzy_filter(&self.peers, &self.search_query, |p| &p.alias)
            .into_iter()
            .cloned()
            .collect();
    }

    pub(crate) fn show_toast(&mut self, message: String, cx: &mut Context<'_, Self>) {
        self.toast = Some(message);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update(cx, |view, cx| {
                view.toast = None;
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn save_config_async(&self) {
        let store = self.config_store.clone();
        let cfg = self.config.clone();
        self.runtime.spawn_blocking(move || {
            let _ = store.save(&cfg);
        });
    }

    pub(crate) fn spawn_db_task<T, F, H>(&self, cx: &mut Context<'_, Self>, work: F, on_ok: H)
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, CoreError> + Send + 'static,
        H: FnOnce(&mut Self, T, &mut Context<'_, Self>) + 'static,
    {
        let (tx, rx) = async_channel::bounded(1);
        self.runtime.spawn_blocking(move || {
            let _ = tx.send_blocking(work());
        });

        cx.spawn(async move |this, cx| match rx.recv().await {
            Ok(Ok(val)) => {
                let _ = this.update(cx, |view, cx| on_ok(view, val, cx));
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |view, cx| view.show_toast(err.to_string(), cx));
            }
            Err(_) => {}
        })
        .detach();
    }
}
