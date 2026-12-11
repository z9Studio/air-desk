use std::sync::Arc;
use std::time::Duration;

use vexel_core::ConnectionTransport;
use vexel_media::{NoopInjector, SyntheticCapturer};
use vexel_net::{ClientEvent, HostConfig, HostServer, RemoteClient};
use vexel_proto::NodeIdentity;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_client_handle_upload_and_download_roundtrip() {
    let remote_root = tempfile::tempdir().expect("remote root");
    let local_dir = tempfile::tempdir().expect("local root");
    let host_id = NodeIdentity::generate().expect("host identity");
    let host = HostServer::start(
        HostConfig {
            identity: host_id.clone(),
            display_name: "Files-Host".to_owned(),
            listen_addr: "127.0.0.1:0".parse().expect("loopback"),
            target_fps: 15,
            password_salt: None,
            password_hash: None,
            allow_keyboard_mouse: true,
            allow_clipboard: true,
            allow_audio: false,
            file_root: remote_root.path().to_path_buf(),
            capturer_factory: Arc::new(|| Ok(Box::new(SyntheticCapturer::new(128, 96)))),
            injector_factory: Arc::new(|| Ok(Box::new(NoopInjector))),
        },
        &tokio::runtime::Handle::current(),
    )
    .expect("start host");

    let (tx, rx) = async_channel::unbounded();
    let handle = RemoteClient::connect(
        host.local_addr(),
        Some(host_id.peer_id().clone()),
        None,
        ConnectionTransport::Loopback,
        tx,
        &tokio::runtime::Handle::current(),
    )
    .expect("connect");

    let payload = b"AirDesk E2E upload and download verification payload".repeat(256);
    let src_path = local_dir.path().join("sample.bin");
    let dl_path = local_dir.path().join("downloaded.bin");
    std::fs::write(&src_path, &payload).expect("write source");

    handle.upload_file(src_path, ".");
    let mut uploaded = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline && !uploaded {
        if let Ok(Ok(ClientEvent::FileTransferred(_))) =
            tokio::time::timeout(Duration::from_secs(1), rx.recv()).await
        {
            uploaded = true;
        }
    }
    assert!(uploaded, "expected FileTransferred event after upload");
    assert_eq!(
        std::fs::read(remote_root.path().join("sample.bin")).expect("remote file"),
        payload
    );

    handle.download_file("sample.bin", dl_path.clone());
    let mut downloaded = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline && !downloaded {
        if let Ok(Ok(ClientEvent::FileTransferred(_))) =
            tokio::time::timeout(Duration::from_secs(1), rx.recv()).await
        {
            downloaded = true;
        }
    }
    assert!(downloaded, "expected FileTransferred event after download");
    assert_eq!(std::fs::read(&dl_path).expect("downloaded"), payload);

    handle.disconnect();
    host.stop();
}
