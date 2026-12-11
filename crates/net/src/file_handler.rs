use std::fs::{self, File};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use quinn::{RecvStream, SendStream};
use vexel_core::CoreError;
use vexel_media::files::{FILE_CHUNK_SIZE, file_digest_blake3, list_directory, resolve_safe_path};
use vexel_proto::FileMsg;

use crate::framed_io::{read_frame, write_frame};

const MAX_UPLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;

struct ActiveUpload {
    path: PathBuf,
    file: File,
    written: u64,
    total_bytes: u64,
    expected_blake3: String,
    hasher: blake3::Hasher,
}

/// Handles a single bidirectional QUIC `FileTransfer` stream on the Host side.
pub(crate) async fn handle_file_stream(
    root: &Path,
    send: &mut SendStream,
    recv: &mut RecvStream,
) -> Result<(), CoreError> {
    let mut upload: Option<ActiveUpload> = None;
    while let Some(msg) = read_frame::<FileMsg>(recv).await? {
        match msg {
            FileMsg::ListDir { path } => match resolve_safe_path(root, &path)
                .and_then(|p| list_directory(&p))
            {
                Ok(entries) => write_frame(send, &FileMsg::DirListing { path, entries }).await?,
                Err(err) => send_error(send, err.to_string()).await?,
            },
            FileMsg::DownloadRequest { path } => {
                if let Err(err) = stream_download(root, &path, send).await {
                    send_error(send, err.to_string()).await?;
                }
            }
            FileMsg::UploadStart {
                remote_dir,
                file_name,
                total_bytes,
                blake3_hex,
            } => {
                abort_partial_upload(&mut upload);
                match start_upload(root, &remote_dir, &file_name, total_bytes, blake3_hex) {
                    Ok(state) => upload = Some(state),
                    Err(err) => send_error(send, err.to_string()).await?,
                }
            }
            FileMsg::FileChunk { offset, data } => {
                let Some(state) = upload.as_mut() else {
                    send_error(send, "unexpected file chunk without UploadStart".to_owned())
                        .await?;
                    continue;
                };
                if let Err(err) = append_upload_chunk(state, offset, &data) {
                    abort_partial_upload(&mut upload);
                    send_error(send, err.to_string()).await?;
                }
            }
            FileMsg::FileDone => {
                let Some(mut state) = upload.take() else {
                    continue;
                };
                match finish_upload(&mut state) {
                    Ok(()) => write_frame(send, &FileMsg::FileDone).await?,
                    Err(err) => {
                        let _ = fs::remove_file(&state.path);
                        send_error(send, err.to_string()).await?;
                    }
                }
            }
            _ => {}
        }
    }
    abort_partial_upload(&mut upload);
    Ok(())
}

async fn stream_download(root: &Path, path: &str, send: &mut SendStream) -> Result<(), CoreError> {
    let resolved = resolve_safe_path(root, path)?;
    let (total_bytes, blake3_hex) = file_digest_blake3(&resolved)?;
    let file_name = resolved
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file.bin")
        .to_owned();
    write_frame(
        send,
        &FileMsg::FileMeta {
            file_name,
            total_bytes,
            blake3_hex,
        },
    )
    .await?;

    let mut file =
        File::open(&resolved).map_err(|err| CoreError::Storage(format!("open failed: {err}")))?;
    let mut buf = vec![0u8; FILE_CHUNK_SIZE];
    let mut offset = 0u64;
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|err| CoreError::Storage(format!("read failed: {err}")))?;
        if n == 0 {
            break;
        }
        write_frame(
            send,
            &FileMsg::FileChunk {
                offset,
                data: buf[..n].to_vec(),
            },
        )
        .await?;
        offset = offset.saturating_add(u64::try_from(n).unwrap_or(0));
    }
    write_frame(send, &FileMsg::FileDone).await
}

fn start_upload(
    root: &Path,
    remote_dir: &str,
    file_name: &str,
    total_bytes: u64,
    blake3_hex: String,
) -> Result<ActiveUpload, CoreError> {
    if total_bytes > MAX_UPLOAD_BYTES {
        return Err(CoreError::Validation(
            "upload exceeds 2 GiB safety limit".to_owned(),
        ));
    }
    let dir = resolve_safe_path(root, remote_dir)?;
    let safe_name = Path::new(file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .ok_or_else(|| CoreError::Validation("invalid upload filename".to_owned()))?;
    let joined = dir.join(safe_name);
    if let Ok(meta) = fs::symlink_metadata(&joined)
        && meta.file_type().is_symlink()
    {
        return Err(CoreError::Validation(
            "cannot overwrite symlink target".to_owned(),
        ));
    }
    let rel = joined
        .strip_prefix(fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf()))
        .ok()
        .and_then(|p| p.to_str())
        .unwrap_or(safe_name);
    let target = resolve_safe_path(root, rel)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|err| CoreError::Storage(err.to_string()))?;
    }
    let file = File::create(&target)
        .map_err(|err| CoreError::Storage(format!("create upload failed: {err}")))?;
    Ok(ActiveUpload {
        path: target,
        file,
        written: 0,
        total_bytes,
        expected_blake3: blake3_hex,
        hasher: blake3::Hasher::new(),
    })
}

fn append_upload_chunk(
    state: &mut ActiveUpload,
    offset: u64,
    data: &[u8],
) -> Result<(), CoreError> {
    if offset != state.written {
        return Err(CoreError::Validation(format!(
            "out-of-order upload chunk: expected offset {}, got {offset}",
            state.written
        )));
    }
    let len_u64 = u64::try_from(data.len())
        .map_err(|_| CoreError::Validation("chunk length overflow".to_owned()))?;
    let next = offset
        .checked_add(len_u64)
        .ok_or_else(|| CoreError::Validation("upload offset overflow".to_owned()))?;
    if next > state.total_bytes {
        return Err(CoreError::Validation(
            "upload data exceeds declared total_bytes".to_owned(),
        ));
    }
    state
        .file
        .write_all(data)
        .map_err(|err| CoreError::Storage(format!("upload write failed: {err}")))?;
    state.hasher.update(data);
    state.written = next;
    Ok(())
}

fn finish_upload(state: &mut ActiveUpload) -> Result<(), CoreError> {
    state
        .file
        .flush()
        .map_err(|err| CoreError::Storage(format!("upload flush failed: {err}")))?;
    if state.written != state.total_bytes {
        return Err(CoreError::Validation(format!(
            "incomplete upload: got {} of {} bytes",
            state.written, state.total_bytes
        )));
    }
    let actual_hex = state.hasher.finalize().to_hex().to_string();
    if actual_hex != state.expected_blake3 {
        return Err(CoreError::Validation(
            "upload checksum mismatch (BLAKE3)".to_owned(),
        ));
    }
    Ok(())
}

fn abort_partial_upload(upload: &mut Option<ActiveUpload>) {
    if let Some(state) = upload.take() {
        drop(state.file);
        let _ = fs::remove_file(&state.path);
    }
}

async fn send_error(send: &mut SendStream, message: String) -> Result<(), CoreError> {
    write_frame(send, &FileMsg::Error { message }).await
}
