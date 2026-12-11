use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Context, PathPromptOptions, RenderImage};

use crate::remote_session::RemoteSessionView;
use crate::session_types::{SessionViewEvent, TransferItem};

impl RemoteSessionView {
    /// Emits an end-session request to the parent workspace.
    pub fn request_end_session(&mut self, cx: &mut Context<'_, Self>) {
        cx.emit(SessionViewEvent::EndRequested);
    }

    /// Pushes local clipboard text to the remote host.
    pub fn push_clipboard(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(item) = cx.read_from_clipboard()
            && let Some(text) = item.text()
            && !text.is_empty()
            && let Some(ref c) = self.client
        {
            self.last_clipboard.clone_from(&text);
            c.send_clipboard_text(text);
        }
    }

    /// Drains any GPU-uploaded images before closing this tab so textures do not leak.
    pub fn take_gpu_images(&mut self) -> Vec<Arc<RenderImage>> {
        let mut out = std::mem::take(&mut self.stale_images);
        if let Some((img, painted)) = self.current_image.take()
            && painted
        {
            out.push(img);
        }
        out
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

    /// Cycles or selects monitor on the remote host.
    pub fn cycle_monitor(&mut self, cx: &mut Context<'_, Self>) {
        if self.monitors.is_empty() {
            self.request_keyframe();
            return;
        }
        let next = (usize::from(self.active_monitor) + 1) % self.monitors.len();
        let idx = self.monitors.get(next).map_or(0, |m| m.index);
        self.active_monitor = idx;
        if let Some(ref c) = self.client {
            c.select_monitor(idx);
        }
        cx.notify();
    }

    /// Toggles stream target frame rate between 60 FPS and 30 FPS and refreshes keyframe.
    pub fn toggle_fps(&mut self, cx: &mut Context<'_, Self>) {
        self.target_fps = if self.target_fps >= 60 { 30 } else { 60 };
        if let Some(ref c) = self.client {
            c.set_fps(self.target_fps);
            c.request_keyframe();
        }
        cx.notify();
    }

    /// Toggles local playback mute for incoming remote audio.
    pub fn toggle_mute(&mut self, cx: &mut Context<'_, Self>) {
        self.audio_muted = !self.audio_muted;
        if let Some(ref c) = self.client {
            c.set_audio_muted(self.audio_muted);
        }
        cx.notify();
    }

    /// Toggles the remote file browser drawer.
    pub fn toggle_files(&mut self, cx: &mut Context<'_, Self>) {
        self.files_open = !self.files_open;
        if self.files_open {
            self.refresh_remote_dir(cx);
        }
        cx.notify();
    }

    /// Refreshes the current remote directory listing.
    pub fn refresh_remote_dir(&mut self, _cx: &mut Context<'_, Self>) {
        if let Some(ref c) = self.client {
            c.list_remote_dir(self.remote_path.clone());
        }
    }

    /// Navigates into a child directory in the remote file browser.
    pub fn enter_remote_dir(&mut self, name: &str, cx: &mut Context<'_, Self>) {
        let next = if self.remote_path == "." || self.remote_path.is_empty() {
            name.to_owned()
        } else {
            format!("{}/{}", self.remote_path.trim_end_matches('/'), name)
        };
        if let Some(ref c) = self.client {
            c.list_remote_dir(next);
        }
        cx.notify();
    }

    /// Navigates up one level in the remote file browser.
    pub fn up_remote_dir(&mut self, cx: &mut Context<'_, Self>) {
        let next = match self.remote_path.rsplit_once('/') {
            Some((parent, _)) if !parent.is_empty() => parent.to_owned(),
            _ => ".".to_owned(),
        };
        if let Some(ref c) = self.client {
            c.list_remote_dir(next);
        }
        cx.notify();
    }

    /// Queues local files for upload into the current remote directory.
    pub fn upload_paths(&mut self, paths: &[PathBuf], cx: &mut Context<'_, Self>) {
        let Some(ref client) = self.client else {
            return;
        };
        let mut count = 0usize;
        for path in paths {
            if path.is_file() {
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file")
                    .to_owned();
                self.transfers.insert(
                    0,
                    TransferItem {
                        file_name: name,
                        direction: "Upload",
                        status: "Transferring via AirLink...".to_owned(),
                        local_path: Some(path.clone()),
                        completed: false,
                    },
                );
                client.upload_file(path.clone(), self.remote_path.clone());
                count += 1;
            }
        }
        if count > 0 {
            self.status_text = format!("Uploading {count} file(s)...");
            cx.notify();
        }
    }

    /// Downloads `entry_name` directly into `local_dir`.
    pub fn download_to_dir(
        &mut self,
        entry_name: &str,
        local_dir: &std::path::Path,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(ref c) = self.client else {
            return;
        };
        let remote_path = if self.remote_path == "." || self.remote_path.is_empty() {
            entry_name.to_owned()
        } else {
            format!("{}/{}", self.remote_path.trim_end_matches('/'), entry_name)
        };
        let dest = local_dir.join(entry_name);
        self.transfers.insert(
            0,
            TransferItem {
                file_name: entry_name.to_owned(),
                direction: "Download",
                status: "Downloading via AirLink...".to_owned(),
                local_path: Some(dest.clone()),
                completed: false,
            },
        );
        c.download_file(remote_path, dest);
        self.status_text = format!("Downloading {entry_name}...");
        cx.notify();
    }

    /// Opens native OS file picker and uploads chosen files to current remote path.
    pub fn prompt_upload(&mut self, cx: &mut Context<'_, Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Select files to AirDrop".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |view, cx| view.upload_paths(&paths, cx));
            }
        })
        .detach();
    }

    /// Prompts save location and downloads `entry_name` from `remote_path`.
    pub fn prompt_download(&mut self, entry_name: &str, cx: &mut Context<'_, Self>) {
        let dir = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let rx = cx.prompt_for_new_path(&dir, Some(entry_name));
        let name_owned = entry_name.to_owned();
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(dest))) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    if let Some(parent) = dest.parent() {
                        view.download_to_dir(&name_owned, parent, cx);
                    }
                });
            }
        })
        .detach();
    }
}
