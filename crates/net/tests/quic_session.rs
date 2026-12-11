use std::sync::Arc;
use std::time::Duration;

use vexel_core::ConnectionTransport;
use vexel_media::{NoopInjector, SyntheticCapturer};
use vexel_net::{ClientEvent, HostConfig, HostServer, RemoteClient};
use vexel_proto::NodeIdentity;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_quic_end_to_end_session_streams_frames_and_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    std::fs::write(temp.path().join("hello.txt"), b"vexel-quic").expect("write sample");

    let host_id = NodeIdentity::generate().expect("host identity");
    let expected_peer = host_id.peer_id().clone();

    let host = HostServer::start(
        HostConfig {
            identity: host_id,
            display_name: "Test-Host".to_owned(),
            listen_addr: "127.0.0.1:0".parse().expect("loopback"),
            target_fps: 30,
            password_salt: None,
            password_hash: None,
            file_root: temp.path().to_path_buf(),
            capturer_factory: Arc::new(|| Ok(Box::new(SyntheticCapturer::new(160, 120)))),
            injector_factory: Arc::new(|| Ok(Box::new(NoopInjector))),
        },
        &tokio::runtime::Handle::current(),
    )
    .expect("start host");

    let (tx, rx) = async_channel::unbounded();
    let handle = RemoteClient::connect(
        host.local_addr(),
        Some(expected_peer),
        None,
        ConnectionTransport::Loopback,
        tx,
        &tokio::runtime::Handle::current(),
    )
    .expect("start client");

    let mut got_connected = false;
    let mut got_frame = false;
    let mut got_listing = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);

    while tokio::time::Instant::now() < deadline && !(got_connected && got_frame && got_listing) {
        if let Ok(Ok(evt)) = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await {
            match evt {
                ClientEvent::Connected { width, height, .. } => {
                    assert_eq!((width, height), (160, 120));
                    got_connected = true;
                    handle.list_remote_dir(".");
                }
                ClientEvent::Frame(frame) => {
                    assert_eq!((frame.width, frame.height), (160, 120));
                    assert_eq!(frame.bgra.len(), 160 * 120 * 4);
                    got_frame = true;
                }
                ClientEvent::DirListing { entries, .. } => {
                    assert!(entries.iter().any(|e| e.name == "hello.txt"));
                    got_listing = true;
                }
                ClientEvent::Error(err) => panic!("unexpected client error: {err}"),
                _ => {}
            }
        }
    }

    handle.disconnect();
    assert!(got_connected, "expected Connected event");
    assert!(got_frame, "expected decoded Frame event");
    assert!(got_listing, "expected DirListing event");
}
