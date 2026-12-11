use tokio::sync::mpsc;
use vexel_core::{ConnectionTransport, SessionMetrics};
use vexel_proto::{ClipboardMsg, ControlMsg, FileEntry, FileMsg, InputMsg};

/// Decoded remote frame ready for GPUI `RenderImage` upload.
#[derive(Debug, Clone)]
pub struct RemoteFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub metrics: SessionMetrics,
}

/// Events emitted asynchronously from a connected [`crate::RemoteClient`] to GPUI.
#[derive(Debug, Clone)]
pub enum ClientEvent {
    Connected {
        peer_id: String,
        display_name: String,
        width: u32,
        height: u32,
        transport: ConnectionTransport,
    },
    Frame(RemoteFrame),
    ClipboardText(String),
    DirListing {
        path: String,
        entries: Vec<FileEntry>,
    },
    Error(String),
    Disconnected(String),
}

/// Thread-safe handle allowing UI code to drive an active remote session.
#[derive(Clone)]
pub struct ClientHandle {
    pub(crate) input: mpsc::UnboundedSender<InputMsg>,
    pub(crate) ctrl: mpsc::UnboundedSender<ControlMsg>,
    pub(crate) file: mpsc::UnboundedSender<FileMsg>,
    pub(crate) clip: mpsc::UnboundedSender<ClipboardMsg>,
}

impl ClientHandle {
    /// Queues a remote mouse/keyboard event onto the dedicated QUIC input stream.
    pub fn send_input(&self, msg: InputMsg) {
        let _ = self.input.send(msg);
    }

    /// Requests an immediate full keyframe from the host.
    pub fn request_keyframe(&self) {
        let _ = self.ctrl.send(ControlMsg::RequestKeyframe);
    }

    /// Requests remote directory listing over the independent `FileTransfer` stream.
    pub fn list_remote_dir(&self, path: impl Into<String>) {
        let _ = self.file.send(FileMsg::ListDir { path: path.into() });
    }

    /// Pushes local clipboard text to the host.
    pub fn send_clipboard_text(&self, text: String) {
        let hash = *blake3::hash(text.as_bytes()).as_bytes();
        let _ = self.clip.send(ClipboardMsg::Text { hash, text });
    }

    /// Gracefully terminates the remote session.
    pub fn disconnect(&self) {
        let _ = self.ctrl.send(ControlMsg::Disconnect {
            reason: "client closed".to_owned(),
        });
    }
}
