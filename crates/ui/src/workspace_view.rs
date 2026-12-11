use std::net::SocketAddr;

use gpui::{AppContext as _, Context, Entity, FocusHandle, Subscription, Window};
use rust_i18n::t;
use vexel_core::{
    ConnectionTransport, DiscoveredPeer, PeerRecord, ThemePreference, VexelConfig, WindowGeometry,
};
use vexel_infra::{AsyncRuntime, ConfigStore, Database};
use vexel_net::{HostServer, LanDiscovery};
use vexel_proto::{NodeIdentity, PeerId};

use crate::host_bridge::{register_with_relay_if_configured, start_host_listener};
use crate::remote_session::RemoteSessionView;
use crate::text_input::{TextInput, TextInputEvent};
use crate::theme::{apply_theme, next_theme_preference};

/// Active navigation section inside Vexel's main workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveSection {
    Connect,
    Lan,
    AddressBook,
    Settings,
    Session(usize),
}

/// Top-level Vexel desktop workspace managing QUIC host, LAN discovery, address book, and sessions.
pub struct WorkspaceView {
    pub(crate) config: VexelConfig,
    pub(crate) config_store: ConfigStore,
    pub(crate) db: Database,
    pub(crate) runtime: AsyncRuntime,
    pub(crate) identity: NodeIdentity,
    pub(crate) host: Option<HostServer>,
    lan: Option<LanDiscovery>,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) section: ActiveSection,
    pub(crate) palette_open: bool,
    pub(crate) toast: Option<String>,
    pub(crate) peers: Vec<PeerRecord>,
    pub(crate) filtered_peers: Vec<PeerRecord>,
    pub(crate) lan_peers: Vec<DiscoveredPeer>,
    pub(crate) search_query: String,
    pub(crate) target_input: Entity<TextInput>,
    pub(crate) password_input: Entity<TextInput>,
    pub(crate) alias_input: Entity<TextInput>,
    pub(crate) search_input: Entity<TextInput>,
    pub(crate) relay_input: Entity<TextInput>,
    pub(crate) sessions: Vec<Entity<RemoteSessionView>>,
    _subscriptions: Vec<Subscription>,
}

impl WorkspaceView {
    /// Initializes Vexel's workspace, background QUIC host, mDNS LAN discovery, and SQLite peers.
    pub fn new(
        mut config: VexelConfig,
        config_store: ConfigStore,
        db: Database,
        runtime: AsyncRuntime,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let identity = config_store
            .ensure_identity(&mut config)
            .unwrap_or_else(|_| NodeIdentity::from_seed(&[1u8; 32]));

        let target_input =
            cx.new(|cx| TextInput::new(t!("connect.remote_target_placeholder").into_owned(), cx));
        let password_input =
            cx.new(|cx| TextInput::new(t!("connect.password_placeholder").into_owned(), cx));
        let alias_input =
            cx.new(|cx| TextInput::new(t!("connect.alias_placeholder").into_owned(), cx));
        let search_input =
            cx.new(|cx| TextInput::new(t!("address_book.search_placeholder").into_owned(), cx));
        let relay_input = cx.new(|cx| {
            let mut input = TextInput::new("127.0.0.1:4243", cx);
            if !config.relay_addr.is_empty() {
                input.set_value(config.relay_addr.clone(), cx);
            }
            input
        });

        let target_sub = cx.subscribe(&target_input, |this, _, event, cx| {
            if matches!(event, TextInputEvent::Submit) {
                this.submit_connect(cx);
            }
        });
        let search_sub = cx.subscribe(&search_input, |this, state, event, cx| {
            if matches!(event, TextInputEvent::Change) {
                state.read(cx).value().clone_into(&mut this.search_query);
                this.recompute_filter();
                cx.notify();
            }
        });
        let bounds_sub = cx.observe_window_bounds(window, |this, window, _| {
            let size = window.bounds().size;
            let next = WindowGeometry {
                width: f32::from(size.width),
                height: f32::from(size.height),
            }
            .clamped();
            if (this.config.window.width - next.width).abs() >= 4.0
                || (this.config.window.height - next.height).abs() >= 4.0
            {
                this.config.window = next;
                this.save_config_async();
            }
        });

        let host = start_host_listener(&config, &identity, &runtime);
        let listen_port = host
            .as_ref()
            .map_or(config.listen_port, |h| h.local_addr().port());
        let lan = spawn_lan_discovery(&identity, &config.device_name, listen_port, cx);
        register_with_relay_if_configured(&config, &identity, listen_port, &runtime);

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window);

        let mut view = Self {
            config,
            config_store,
            db,
            runtime,
            identity,
            host,
            lan,
            focus_handle,
            section: ActiveSection::Connect,
            palette_open: false,
            toast: None,
            peers: Vec::new(),
            filtered_peers: Vec::new(),
            lan_peers: Vec::new(),
            search_query: String::new(),
            target_input,
            password_input,
            alias_input,
            search_input,
            relay_input,
            sessions: Vec::new(),
            _subscriptions: vec![target_sub, search_sub, bounds_sub],
        };
        view.refresh_peers(cx);
        view
    }

    #[must_use]
    pub fn filtered_peers(&self) -> &[PeerRecord] {
        &self.filtered_peers
    }

    pub fn set_section(&mut self, section: ActiveSection, cx: &mut Context<'_, Self>) {
        self.section = section;
        cx.notify();
    }

    pub fn select_session(&mut self, idx: usize, cx: &mut Context<'_, Self>) {
        if idx < self.sessions.len() {
            self.section = ActiveSection::Session(idx);
            cx.notify();
        }
    }

    pub fn close_session(&mut self, idx: usize, cx: &mut Context<'_, Self>) {
        if idx < self.sessions.len() {
            let sess = self.sessions.remove(idx);
            sess.update(cx, |s, _| s.disconnect());
            self.section = ActiveSection::Connect;
            cx.notify();
        }
    }

    pub fn close_palette(&mut self, cx: &mut Context<'_, Self>) {
        self.palette_open = false;
        cx.notify();
    }

    pub fn toggle_theme(&mut self, cx: &mut Context<'_, Self>) {
        self.set_theme(next_theme_preference(self.config.theme), cx);
    }

    pub fn set_theme(&mut self, pref: ThemePreference, cx: &mut Context<'_, Self>) {
        self.config.theme = pref;
        apply_theme(pref, cx);
        self.save_config_async();
        cx.notify();
    }

    pub fn save_relay_setting(&mut self, cx: &mut Context<'_, Self>) {
        self.config.relay_addr = self.relay_input.read(cx).value().trim().to_owned();
        self.save_config_async();
        self.show_toast(t!("settings.saved_toast").into_owned(), cx);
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
        let pid = PeerId::parse(peer_id).ok();
        self.save_peer_async(peer_id, alias, addr_str, cx);
        self.open_session(
            alias.to_owned(),
            addr,
            pid,
            None,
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
            let pid = PeerId::parse(peer_id).ok();
            self.open_session(
                alias.to_owned(),
                addr,
                pid,
                None,
                ConnectionTransport::QuicDirect,
                cx,
            );
        } else {
            self.target_input
                .update(cx, |s, cx| s.set_value(peer_id, cx));
            self.set_section(ActiveSection::Connect, cx);
        }
    }

    pub fn toggle_pin(&mut self, id: i64, cx: &mut Context<'_, Self>) {
        let db = self.db.clone();
        self.spawn_db_task(
            cx,
            move || db.toggle_pin(id),
            |view, updated, cx| {
                if let Some(p) = view.peers.iter_mut().find(|x| x.id == updated.id) {
                    *p = updated;
                }
                view.recompute_filter();
                cx.notify();
            },
        );
    }

    pub fn delete_peer(&mut self, id: i64, cx: &mut Context<'_, Self>) {
        let db = self.db.clone();
        self.spawn_db_task(
            cx,
            move || db.delete_peer(id),
            move |view, (), cx| {
                view.peers.retain(|x| x.id != id);
                view.recompute_filter();
                cx.notify();
            },
        );
    }
}

fn spawn_lan_discovery(
    identity: &NodeIdentity,
    device_name: &str,
    listen_port: u16,
    cx: &mut Context<'_, WorkspaceView>,
) -> Option<LanDiscovery> {
    let (lan_tx, lan_rx) = async_channel::bounded::<()>(8);
    let lan = LanDiscovery::start(
        identity.peer_id().clone(),
        device_name,
        listen_port,
        move || {
            let _ = lan_tx.try_send(());
        },
    )
    .ok();
    cx.spawn(async move |this, cx| {
        while lan_rx.recv().await.is_ok() {
            if this
                .update(cx, |view, cx| {
                    if let Some(ref disc) = view.lan {
                        view.lan_peers = disc.peers();
                        cx.notify();
                    }
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
    lan
}
