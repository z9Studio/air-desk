use std::fs::File;
use std::io::{Read as _, Write as _};
use std::path::PathBuf;

use quinn::{RecvStream, SendStream};
use tokio::sync::mpsc;
use vexel_core::CoreError;
use vexel_media::files::{FILE_CHUNK_SIZE, file_digest_blake3};
use vexel_proto::{FileMsg, ProtoError};

use crate::client_types::{ClientEvent, FileCommand};
use crate::framed_io::{read_frame, write_frame};

/// Runs sequential RPC commands over the QUIC `FileTransfer` bidirectional stream.
pub(crate) async fn run_file_client_loop(
    mut file_send: SendStream,
    mut file_recv: RecvStream,
    mut file_rx: mpsc::UnboundedReceiver<FileCommand>,
    events_tx: async_channel::Sender<ClientEvent>,
) {
    while let Some(cmd) = file_rx.recv().await {
        let res = match cmd {
            FileCommand::ListDir(path) => {
                handle_list_dir(&mut file_send, &mut file_recv, path, &events_tx).await
            }
            FileCommand::UploadFile {
                local_path,
                remote_dir,
            } => {
                handle_upload(
                    &mut file_send,
                    &mut file_recv,
                    local_path,
                    remote_dir,
                    &events_tx,
                )
                .await
            }
            FileCommand::DownloadFile {
                remote_path,
                local_dest,
            } => {
                handle_download(
                    &mut file_send,
                    &mut file_recv,
                    remote_path,
                    local_dest,
                    &events_tx,
                )
                .await
            }
        };
        if let Err(err) = res {
            let _ = events_tx.send(ClientEvent::Error(err.to_string())).await;
        }
    }
}

async fn handle_list_dir(
    send: &mut SendStream,
    recv: &mut RecvStream,
    path: String,
    events_tx: &async_channel::Sender<ClientEvent>,
) -> Result<(), CoreError> {
    write_frame(send, &FileMsg::ListDir { path }).await?;
    match read_frame::<FileMsg>(recv).await? {
        Some(FileMsg::DirListing { path, entries }) => {
            let _ = events_tx
                .send(ClientEvent::DirListing { path, entries })
                .await;
            Ok(())
        }
        Some(FileMsg::Error { message }) => Err(CoreError::Storage(message)),
        other => Err(CoreError::Protocol(ProtoError::Wire(format!(
            "unexpected file reply: {other:?}"
        )))),
    }
}

async fn handle_upload(
    send: &mut SendStream,
    recv: &mut RecvStream,
    local_path: PathBuf,
    remote_dir: String,
    events_tx: &async_channel::Sender<ClientEvent>,
) -> Result<(), CoreError> {
    let file_name = local_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| CoreError::Validation("invalid upload filename".to_owned()))?
        .to_owned();
    let (total_bytes, blake3_hex) = file_digest_blake3(&local_path)?;
    write_frame(
        send,
        &FileMsg::UploadStart {
            remote_dir: remote_dir.clone(),
            file_name: file_name.clone(),
            total_bytes,
            blake3_hex,
        },
    )
    .await?;

    let mut file =
        File::open(&local_path).map_err(|err| CoreError::Storage(format!("open failed: {err}")))?;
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
    write_frame(send, &FileMsg::FileDone).await?;

    match read_frame::<FileMsg>(recv).await? {
        Some(FileMsg::FileDone) => {
            let _ = events_tx
                .send(ClientEvent::FileTransferred(format!(
                    "Uploaded {file_name}"
                )))
                .await;
            handle_list_dir(send, recv, remote_dir, events_tx).await
        }
        Some(FileMsg::Error { message }) => Err(CoreError::Storage(message)),
        other => Err(CoreError::Protocol(ProtoError::Wire(format!(
            "unexpected upload reply: {other:?}"
        )))),
    }
}

async fn handle_download(
    send: &mut SendStream,
    recv: &mut RecvStream,
    remote_path: String,
    local_dest: PathBuf,
    events_tx: &async_channel::Sender<ClientEvent>,
) -> Result<(), CoreError> {
    write_frame(send, &FileMsg::DownloadRequest { path: remote_path }).await?;
    let (file_name, total_bytes, expected_hex) = match read_frame::<FileMsg>(recv).await? {
        Some(FileMsg::FileMeta {
            file_name,
            total_bytes,
            blake3_hex,
        }) => (file_name, total_bytes, blake3_hex),
        Some(FileMsg::Error { message }) => return Err(CoreError::Storage(message)),
        other => {
            return Err(CoreError::Protocol(ProtoError::Wire(format!(
                "expected FileMeta, got {other:?}"
            ))));
        }
    };

    let mut out = File::create(&local_dest)
        .map_err(|err| CoreError::Storage(format!("create dest failed: {err}")))?;
    let mut hasher = blake3::Hasher::new();
    let mut written = 0u64;
    loop {
        match read_frame::<FileMsg>(recv).await? {
            Some(FileMsg::FileChunk { offset, data }) => {
                if offset != written {
                    let _ = std::fs::remove_file(&local_dest);
                    return Err(CoreError::Protocol(ProtoError::Wire(
                        "out-of-order download chunk".to_owned(),
                    )));
                }
                out.write_all(&data)
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                hasher.update(&data);
                written = written.saturating_add(u64::try_from(data.len()).unwrap_or(0));
            }
            Some(FileMsg::FileDone) => break,
            Some(FileMsg::Error { message }) => {
                let _ = std::fs::remove_file(&local_dest);
                return Err(CoreError::Storage(message));
            }
            other => {
                let _ = std::fs::remove_file(&local_dest);
                return Err(CoreError::Protocol(ProtoError::Wire(format!(
                    "unexpected download frame: {other:?}"
                ))));
            }
        }
    }
    out.flush()
        .map_err(|err| CoreError::Storage(format!("flush dest failed: {err}")))?;
    if written != total_bytes || hasher.finalize().to_hex().as_str() != expected_hex {
        let _ = std::fs::remove_file(&local_dest);
        return Err(CoreError::Validation(
            "download checksum mismatch".to_owned(),
        ));
    }
    let _ = events_tx
        .send(ClientEvent::FileTransferred(format!(
            "Downloaded {file_name}"
        )))
        .await;
    Ok(())
}
