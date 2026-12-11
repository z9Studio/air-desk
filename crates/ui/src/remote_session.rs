use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Bounds, ClipboardItem, Context, EventEmitter, ExternalPaths, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, RenderImage,
    Styled as _, Window, div,
};
use parking_lot::Mutex;
use rust_i18n::t;
use vexel_core::{ConnectionTransport, SessionMetrics};
use vexel_infra::AsyncRuntime;
use vexel_net::{ClientEvent, ClientHandle, RemoteClient};
use vexel_proto::{FileEntry, KeyCode, MonitorInfo, PeerId};

use crate::remote_canvas::{build_render_image, render_remote_canvas};
use crate::session_chrome::{
    render_files_drawer, render_floating_pill, render_session_placeholder,
};
use crate::session_types::{SessionViewEvent, TransferItem};
use crate::theme::theme;

/// GPUI view owning one live QUIC remote desktop session, GPU frame buffer, and file drawer.
pub struct RemoteSessionView {
    pub title: String,
    pub peer_id: String,
    pub connected: bool,
    pub status_text: String,
    pub metrics: SessionMetrics,
    pub files_open: bool,
    pub remote_path: String,
    pub remote_files: Vec<FileEntry>,
    pub monitors: Vec<MonitorInfo>,
    pub active_monitor: u8,
    pub audio_muted: bool,
    pub target_fps: u8,
    pub transfers: Vec<TransferItem>,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) client: Option<ClientHandle>,
    pub(crate) current_image: Option<(Arc<RenderImage>, bool)>,
    pub(crate) stale_images: Vec<Arc<RenderImage>>,
    pub(crate) frame_size: (u32, u32),
    pub(crate) last_bounds: Arc<Mutex<Bounds<Pixels>>>,
    pub(crate) pressed_keys: Arc<Mutex<HashMap<String, KeyCode>>>,
    pub(crate) last_clipboard: String,
}

impl EventEmitter<SessionViewEvent> for RemoteSessionView {}

impl RemoteSessionView {
    /// Spawns a new QUIC connection to `addr` and streams incoming frames into GPUI.
    pub fn connect(
        title: String,
        addr: SocketAddr,
        expected_peer_id: Option<PeerId>,
        password: Option<String>,
        transport: ConnectionTransport,
        runtime: &AsyncRuntime,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let (tx, rx) = async_channel::unbounded();
        let client = RemoteClient::connect(
            addr,
            expected_peer_id,
            password,
            transport,
            tx,
            &runtime.handle(),
        )
        .ok();
        let status_text = if client.is_some() {
            t!("session.connecting").into_owned()
        } else {
            "Failed to start QUIC client".to_owned()
        };
        cx.spawn(async move |this, cx| {
            while let Ok(evt) = rx.recv().await {
                if this
                    .update(cx, |view, cx| view.handle_client_event(evt, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            title,
            peer_id: addr.to_string(),
            connected: false,
            status_text,
            metrics: SessionMetrics {
                transport,
                ..SessionMetrics::default()
            },
            files_open: false,
            remote_path: ".".to_owned(),
            remote_files: Vec::new(),
            monitors: Vec::new(),
            active_monitor: 0,
            audio_muted: false,
            target_fps: 60,
            transfers: Vec::new(),
            focus_handle: cx.focus_handle(),
            client,
            current_image: None,
            stale_images: Vec::new(),
            frame_size: (0, 0),
            last_bounds: Arc::new(Mutex::new(Bounds::default())),
            pressed_keys: Arc::new(Mutex::new(HashMap::new())),
            last_clipboard: String::new(),
        }
    }

    fn handle_client_event(&mut self, evt: ClientEvent, cx: &mut Context<'_, Self>) {
        match evt {
            ClientEvent::Connected {
                peer_id,
                display_name,
                width,
                height,
                transport,
            } => {
                self.connected = true;
                self.peer_id = peer_id;
                if !display_name.is_empty() {
                    self.title = display_name;
                }
                self.frame_size = (width, height);
                self.metrics.transport = transport;
                self.status_text = format!("Connected ({width}x{height})");
                if let Some(ref c) = self.client {
                    c.list_remote_dir(self.remote_path.clone());
                }
                cx.notify();
            }
            ClientEvent::Monitors(monitors) => {
                self.active_monitor = monitors
                    .iter()
                    .find(|m| m.is_primary)
                    .map_or(0, |m| m.index);
                self.monitors = monitors;
                cx.notify();
            }
            ClientEvent::Frame(frame) => {
                self.metrics = frame.metrics;
                self.frame_size = (frame.width, frame.height);
                if let Some(next_img) = build_render_image(frame.width, frame.height, frame.bgra) {
                    if let Some((prev, painted)) = self.current_image.replace((next_img, false))
                        && painted
                    {
                        self.stale_images.push(prev);
                    }
                    cx.notify();
                }
            }
            ClientEvent::DirListing { path, entries } => {
                self.remote_path = path;
                self.remote_files = entries;
                cx.notify();
            }
            ClientEvent::FileTransferred(msg) => {
                self.status_text.clone_from(&msg);
                for item in &mut self.transfers {
                    if !item.completed && msg.contains(&item.file_name) {
                        item.completed = true;
                        item.status.clone_from(&msg);
                    }
                }
                cx.notify();
            }
            ClientEvent::Error(err) => {
                self.status_text = err;
                cx.notify();
            }
            ClientEvent::Disconnected(reason) => {
                self.connected = false;
                self.status_text = format!("Disconnected: {reason}");
                cx.notify();
            }
            ClientEvent::ClipboardText(text) => {
                if text != self.last_clipboard {
                    self.last_clipboard.clone_from(&text);
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }
        }
    }
}

impl Focusable for RemoteSessionView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for RemoteSessionView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let colors = theme(cx);
        let stale = std::mem::take(&mut self.stale_images);
        let current = self.current_image.as_mut().map(|(img, painted)| {
            *painted = true;
            Arc::clone(img)
        });
        let pane = if current.is_some() {
            let bounds = &self.last_bounds;
            let keys = &self.pressed_keys;
            let cli = self.client.as_ref();
            render_remote_canvas(current, stale, self.frame_size, bounds, keys, cli)
                .into_any_element()
        } else {
            render_session_placeholder(self.status_text.clone(), colors)
        };
        let floating_pill = render_floating_pill(
            self.monitors.len(),
            self.active_monitor,
            self.files_open,
            self.audio_muted,
            self.target_fps,
            cx,
        );
        let canvas_stage = div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(pane)
            .child(floating_pill);

        div()
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.upload_paths(paths.paths(), cx);
            }))
            .child(canvas_stage)
            .when(self.files_open, |el| {
                el.child(render_files_drawer(
                    &self.remote_path,
                    &self.remote_files,
                    cx,
                ))
            })
    }
}
