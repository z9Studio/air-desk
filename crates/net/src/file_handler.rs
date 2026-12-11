use std::path::{Path, PathBuf};

use quinn::{RecvStream, SendStream};
use vexel_core::CoreError;
use vexel_media::files::{
    FILE_CHUNK_SIZE, file_digest_blake3, list_directory, read_file_chunk, resolve_safe_path,
    write_file_chunk,
};
use vexel_proto::FileMsg;

use crate::framed_io::{read_frame, write_frame};

/// Handles a single bidirectional QUIC `FileTransfer` stream on the Host side.
pub(crate) async fn handle_file_stream(
    root: &Path,
    send: &mut SendStream,
    recv: &mut RecvStream,
) -> Result<(), CoreError> {
    let mut upload_target: Option<PathBuf> = None;
    while let Some(msg) = read_frame::<FileMsg>(recv).await? {
        match msg {
            FileMsg::ListDir { path } => {
                let resolved = resolve_safe_path(root, &path)?;
                match list_directory(&resolved) {
                    Ok(entries) => {
                        write_frame(send, &FileMsg::DirListing { path, entries }).await?;
                    }
                    Err(err) => {
                        write_frame(
                            send,
                            &FileMsg::Error {
                                message: err.to_string(),
                            },
                        )
                        .await?;
                    }
                }
            }
            FileMsg::DownloadRequest { path } => {
                let resolved = resolve_safe_path(root, &path)?;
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
                let mut offset = 0u64;
                while offset < total_bytes {
                    let chunk = read_file_chunk(&resolved, offset, FILE_CHUNK_SIZE)?;
                    if chunk.is_empty() {
                        break;
                    }
                    let n = u64::try_from(chunk.len()).unwrap_or(0);
                    write_frame(
                        send,
                        &FileMsg::FileChunk {
                            offset,
                            data: chunk,
                        },
                    )
                    .await?;
                    offset = offset.saturating_add(n);
                }
                write_frame(send, &FileMsg::FileDone).await?;
            }
            FileMsg::UploadStart {
                remote_dir,
                file_name,
                ..
            } => {
                let dir = resolve_safe_path(root, &remote_dir)?;
                let safe_name = Path::new(&file_name)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| CoreError::Validation("invalid upload filename".to_owned()))?
                    .to_owned();
                upload_target = Some(dir.join(safe_name));
            }
            FileMsg::FileChunk { offset, data } => {
                if let Some(ref target) = upload_target {
                    write_file_chunk(target, offset, &data)?;
                }
            }
            FileMsg::FileDone => {
                upload_target = None;
                write_frame(send, &FileMsg::FileDone).await?;
            }
            _ => {}
        }
    }
    Ok(())
}
