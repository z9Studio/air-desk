use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Context, Entity, FocusHandle, RenderImage, Subscription, Window};
use tokio::sync::Notify;
use vexel_core::{DiscoveredPeer, PeerRecord, ThemePreference, VexelConfig, WindowGeometry};
use vexel_infra::{AsyncRuntime, ConfigStore, Database};
use vexel_media::list_directory;
use vexel_net::{HostServer, LanDiscovery};
use vexel_proto::{FileEntry, NodeIdentity};

use crate::host_bridge::{start_host_listener, start_relay_agent};
use crate::remote_session::RemoteSessionView;
use crate::text_input::{TextInput, TextInputEvent};
use crate::theme::{apply_theme, next_theme_preference};
use crate::workspace_tasks::{AddPeerInputs, init_add_inputs, init_inputs, spawn_lan_discovery};

/// Active navigation section inside `AirDesk`'s main workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveSection {
    Connect,
    Favorites,
    AddressBook,
    SharedFiles,
    Lan,
    Security,
    Settings,
    Session(usize),
}

/// Top-level `AirDesk` desktop workspace managing QUIC host, LAN discovery, address book, and sessions.
pub struct WorkspaceView {
    pub(crate) config: VexelConfig,
    pub(crate) config_store: ConfigStore,
    pub(crate) db: Database,
    pub(crate) runtime: AsyncRuntime,
    pub(crate) identity: NodeIdentity,
    pub(crate) host: Option<HostServer>,
    pub(crate) host_pin: Option<String>,
    pub(crate) relay_stop: Option<Arc<Notify>>,
    pub(crate) lan: Option<LanDiscovery>,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) section: ActiveSection,
    pub(crate) palette_open: bool,
    pub(crate) show_connect_options: bool,
    pub(crate) add_modal_open: bool,
    pub(crate) toast: Option<String>,
    pub(crate) peers: Vec<PeerRecord>,
    pub(crate) filtered_peers: Vec<PeerRecord>,
    pub(crate) lan_peers: Vec<DiscoveredPeer>,
    pub(crate) local_dir: PathBuf,
    pub(crate) local_files: Vec<FileEntry>,
    pub(crate) selected_local_file: Option<String>,
    pub(crate) selected_remote_file: Option<String>,
    pub(crate) search_query: String,
    pub(crate) target_input: Entity<TextInput>,
    pub(crate) password_input: Entity<TextInput>,
    pub(crate) alias_input: Entity<TextInput>,
    pub(crate) search_input: Entity<TextInput>,
    pub(crate) relay_input: Entity<TextInput>,
    pub(crate) settings_password_input: Entity<TextInput>,
    pub(crate) add_inputs: AddPeerInputs,
    pub(crate) sessions: Vec<Entity<RemoteSessionView>>,
    pub(crate) pending_drop_images: Vec<Arc<RenderImage>>,
    pub(crate) bounds_save_seq: u64,
    pub(crate) subscriptions: Vec<Subscription>,
}

impl WorkspaceView {
    /// Initializes `AirDesk`'s workspace, background QUIC host, mDNS LAN discovery, and SQLite peers.
    pub fn new(
        mut config: VexelConfig,
        config_store: ConfigStore,
        db: Database,
        runtime: AsyncRuntime,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut identity_warn = None;
        let identity = match config_store.ensure_identity(&mut config) {
            Ok(id) => id,
            Err(err) => {
                identity_warn = Some(format!("Temporary Peer ID (config save failed: {err})"));
                NodeIdentity::generate().unwrap_or_else(|_| NodeIdentity::from_seed(&[7u8; 32]))
            }
        };

        let (
            target_input,
            password_input,
            alias_input,
            search_input,
            relay_input,
            settings_password_input,
        ) = init_inputs(&config, cx);
        let add_inputs = init_add_inputs(cx);
        let subscriptions = init_subscriptions(&target_input, &search_input, window, cx);

        let host_out = start_host_listener(&config, &config_store, &identity, &runtime);
        let listen_port = host_out
            .server
            .as_ref()
            .map_or(config.listen_port, |h| h.local_addr().port());
        let lan = spawn_lan_discovery(&identity, &config.device_name, listen_port, cx);
        let relay_stop = start_relay_agent(&config, &identity, listen_port, &runtime);
        let local_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let local_files = list_directory(&local_dir).unwrap_or_default();

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window);

        let mut view = Self {
            config,
            config_store,
            db,
            runtime,
            identity,
            host: host_out.server,
            host_pin: host_out.access_pin,
            relay_stop,
            lan,
            focus_handle,
            section: ActiveSection::Connect,
            palette_open: false,
            show_connect_options: false,
            add_modal_open: false,
            toast: identity_warn,
            peers: Vec::new(),
            filtered_peers: Vec::new(),
            lan_peers: Vec::new(),
            local_dir,
            local_files,
            selected_local_file: None,
            selected_remote_file: None,
            search_query: String::new(),
            target_input,
            password_input,
            alias_input,
            search_input,
            relay_input,
            settings_password_input,
            add_inputs,
            sessions: Vec::new(),
            pending_drop_images: Vec::new(),
            bounds_save_seq: 0,
            subscriptions,
        };
        view.refresh_peers(cx);
        view
    }

    #[must_use]
    pub fn filtered_peers(&self) -> &[PeerRecord] {
        &self.filtered_peers
    }

    #[must_use]
    pub fn favorite_peers(&self) -> Vec<&PeerRecord> {
        self.filtered_peers.iter().filter(|p| p.pinned).collect()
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
            let imgs = sess.update(cx, |s, _| {
                s.disconnect();
                s.take_gpu_images()
            });
            self.pending_drop_images.extend(imgs);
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
}

fn init_subscriptions(
    target_input: &Entity<TextInput>,
    search_input: &Entity<TextInput>,
    window: &mut Window,
    cx: &mut Context<'_, WorkspaceView>,
) -> Vec<Subscription> {
    let target_sub = cx.subscribe(target_input, |this, _, event, cx| {
        if matches!(event, TextInputEvent::Submit) {
            this.submit_connect(cx);
        }
    });
    let search_sub = cx.subscribe(search_input, |this, state, event, cx| {
        if matches!(event, TextInputEvent::Change) {
            state.read(cx).value().clone_into(&mut this.search_query);
            this.recompute_filter();
            cx.notify();
        }
    });
    let bounds_sub = cx.observe_window_bounds(window, |this, window, cx| {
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
            this.schedule_debounced_config_save(cx);
        }
    });
    let appearance_sub = cx.observe_window_appearance(window, |this, _, cx| {
        if this.config.theme == ThemePreference::System {
            apply_theme(ThemePreference::System, cx);
            cx.notify();
        }
    });
    vec![target_sub, search_sub, bounds_sub, appearance_sub]
}
