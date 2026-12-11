use std::net::SocketAddr;
use std::sync::Arc;

use gpui::{
    Bounds, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, RenderImage, Styled as _, Window, div,
};
use parking_lot::Mutex;
use rust_i18n::t;
use vexel_core::{ConnectionTransport, SessionMetrics};
use vexel_infra::AsyncRuntime;
use vexel_net::{ClientEvent, ClientHandle, RemoteClient};
use vexel_proto::{FileEntry, PeerId};

use crate::remote_canvas::{build_render_image, render_remote_canvas};
use crate::session_chrome::{render_files_drawer, render_session_toolbar};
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
    focus_handle: FocusHandle,
    client: Option<ClientHandle>,
    current_image: Option<Arc<RenderImage>>,
    stale_images: Vec<Arc<RenderImage>>,
    frame_size: (u32, u32),
    last_bounds: Arc<Mutex<Bounds<Pixels>>>,
}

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
            focus_handle: cx.focus_handle(),
            client,
            current_image: None,
            stale_images: Vec::new(),
            frame_size: (0, 0),
            last_bounds: Arc::new(Mutex::new(Bounds::default())),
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
                cx.notify();
            }
            ClientEvent::Frame(frame) => {
                self.metrics = frame.metrics;
                self.frame_size = (frame.width, frame.height);
                if let Some(next_img) = build_render_image(frame.width, frame.height, frame.bgra) {
                    if let Some(prev) = self.current_image.replace(next_img) {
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
            ClientEvent::Error(err) => {
                self.status_text = err;
                cx.notify();
            }
            ClientEvent::Disconnected(reason) => {
                self.connected = false;
                self.status_text = format!("Disconnected: {reason}");
                cx.notify();
            }
            ClientEvent::ClipboardText(_) => {}
        }
    }

    /// Sends disconnect over QUIC.
    pub fn disconnect(&mut self) {
        if let Some(ref c) = self.client {
            c.disconnect();
        }
        self.connected = false;
    }

    /// Requests a full keyframe from the remote host.
    pub fn request_keyframe(&self) {
        if let Some(ref c) = self.client {
            c.request_keyframe();
        }
    }

    /// Toggles the remote file browser drawer.
    pub fn toggle_files(&mut self, cx: &mut Context<'_, Self>) {
        self.files_open = !self.files_open;
        if self.files_open
            && let Some(ref c) = self.client
        {
            c.list_remote_dir(self.remote_path.clone());
        }
        cx.notify();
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
        let toolbar = render_session_toolbar(self.metrics, self.files_open, cx);

        let mut body =
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(div().flex_1().min_h_0().relative().child(
                    if self.current_image.is_some() {
                        render_remote_canvas(
                            self.current_image.clone(),
                            stale,
                            self.frame_size,
                            &self.last_bounds,
                            self.client.as_ref(),
                        )
                        .into_any_element()
                    } else {
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .text_color(colors.muted_foreground)
                            .child(self.status_text.clone())
                            .into_any_element()
                    },
                ));

        if self.files_open {
            body = body.child(render_files_drawer(&self.remote_files, cx));
        }

        div()
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(body)
    }
}
