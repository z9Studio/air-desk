use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Notify;
use vexel_core::ConnectionTransport;
use vexel_media::{NoopInjector, SyntheticCapturer};
use vexel_net::{ClientEvent, HostConfig, HostServer, RelayClient, RemoteClient};
use vexel_proto::NodeIdentity;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_relay_signed_register_lookup_and_bridge() {
    let listener = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind probe");
    let relay_addr: SocketAddr = listener.local_addr().expect("local addr");
    drop(listener);

    let server_task = tokio::spawn(async move {
        let _ = vexel_relay::run_relay_server(relay_addr).await;
    });

    tokio::time::sleep(Duration::from_millis(80)).await;

    let temp = tempfile::tempdir().expect("tempdir");
    let host_id = NodeIdentity::generate().expect("host id");
    let target_peer = host_id.peer_id().clone();
    let host = HostServer::start(
        HostConfig {
            identity: host_id.clone(),
            display_name: "Relay-Host".to_owned(),
            listen_addr: "127.0.0.1:0".parse().expect("loopback"),
            target_fps: 20,
            password_salt: None,
            password_hash: None,
            allow_keyboard_mouse: true,
            allow_clipboard: true,
            allow_audio: false,
            file_root: temp.path().to_path_buf(),
            capturer_factory: Arc::new(|| Ok(Box::new(SyntheticCapturer::new(128, 96)))),
            injector_factory: Arc::new(|| Ok(Box::new(NoopInjector))),
        },
        &tokio::runtime::Handle::current(),
    )
    .expect("start host");

    let host_port = host.local_addr().port();
    let shutdown = Arc::new(Notify::new());
    let host_relay = RelayClient::new(relay_addr).expect("host relay client");
    let relay_loop = tokio::spawn({
        let shutdown = Arc::clone(&shutdown);
        let rt = tokio::runtime::Handle::current();
        async move {
            let _ = host_relay
                .run_host_relay_loop(
                    host_id,
                    host_port,
                    "Studio-Mac".to_owned(),
                    host_port,
                    shutdown,
                    rt,
                )
                .await;
        }
    });

    tokio::time::sleep(Duration::from_millis(100)).await;

    let caller_id = NodeIdentity::generate().expect("caller id");
    let caller_relay = RelayClient::new(relay_addr).expect("caller relay client");
    let found = caller_relay
        .lookup(&target_peer)
        .await
        .expect("lookup")
        .expect("peer should be found");
    assert_eq!(found.1, "Studio-Mac");

    let proxy_addr = caller_relay
        .open_bridge_proxy(&caller_id, &target_peer, &tokio::runtime::Handle::current())
        .await
        .expect("bridge proxy");

    let (tx, rx) = async_channel::unbounded();
    let handle = RemoteClient::connect(
        proxy_addr,
        Some(target_peer),
        None,
        ConnectionTransport::QuicRelay,
        tx,
        &tokio::runtime::Handle::current(),
    )
    .expect("connect via relay");

    let mut got_frame = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline && !got_frame {
        if let Ok(Ok(ClientEvent::Frame(_))) =
            tokio::time::timeout(Duration::from_secs(2), rx.recv()).await
        {
            got_frame = true;
        }
    }
    handle.disconnect();
    shutdown.notify_waiters();
    relay_loop.abort();
    server_task.abort();
    assert!(got_frame, "expected video frame over E2E relay bridge");
}
