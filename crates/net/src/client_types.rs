use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::mpsc;
use vexel_core::{ConnectionTransport, SessionMetrics};
use vexel_proto::{ClipboardMsg, ControlMsg, FileEntry, InputMsg, MonitorInfo};

/// Decoded remote frame ready for GPUI `RenderImage` upload.
#[derive(Debug, Clone)]
pub struct RemoteFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub metrics: SessionMetrics,
}

/// Commands queued onto the independent `FileTransfer` bidirectional QUIC stream.
#[derive(Debug, Clone)]
pub enum FileCommand {
    ListDir(String),
    UploadFile {
        local_path: PathBuf,
        remote_dir: String,
    },
    DownloadFile {
        remote_path: String,
        local_dest: PathBuf,
    },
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
    Monitors(Vec<MonitorInfo>),
    Frame(RemoteFrame),
    ClipboardText(String),
    DirListing {
        path: String,
        entries: Vec<FileEntry>,
    },
    FileTransferred(String),
    Error(String),
    Disconnected(String),
}

/// Thread-safe handle allowing UI code to drive an active remote session.
#[derive(Clone)]
pub struct ClientHandle {
    pub(crate) input: mpsc::UnboundedSender<InputMsg>,
    pub(crate) ctrl: mpsc::UnboundedSender<ControlMsg>,
    pub(crate) file: mpsc::UnboundedSender<FileCommand>,
    pub(crate) clip: mpsc::UnboundedSender<ClipboardMsg>,
    pub(crate) audio_muted: Arc<AtomicBool>,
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

    /// Switches which monitor the remote host captures and streams.
    pub fn select_monitor(&self, index: u8) {
        let _ = self.ctrl.send(ControlMsg::SelectMonitor { index });
    }

    /// Adjusts host stream capture FPS preset.
    pub fn set_fps(&self, fps: u8) {
        let _ = self.ctrl.send(ControlMsg::SetFps { fps });
    }

    /// Mutes or unmutes local playback of remote audio.
    pub fn set_audio_muted(&self, muted: bool) {
        self.audio_muted.store(muted, Ordering::Release);
    }

    /// Requests remote directory listing over the independent `FileTransfer` stream.
    pub fn list_remote_dir(&self, path: impl Into<String>) {
        let _ = self.file.send(FileCommand::ListDir(path.into()));
    }

    /// Uploads a local file to `remote_dir` with BLAKE3 integrity verification.
    pub fn upload_file(&self, local_path: PathBuf, remote_dir: impl Into<String>) {
        let _ = self.file.send(FileCommand::UploadFile {
            local_path,
            remote_dir: remote_dir.into(),
        });
    }

    /// Downloads a remote file at `remote_path` into `local_dest` with BLAKE3 verification.
    pub fn download_file(&self, remote_path: impl Into<String>, local_dest: PathBuf) {
        let _ = self.file.send(FileCommand::DownloadFile {
            remote_path: remote_path.into(),
            local_dest,
        });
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
