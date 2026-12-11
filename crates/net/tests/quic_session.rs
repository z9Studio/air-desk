use std::sync::Arc;
use std::time::Duration;

use vexel_core::ConnectionTransport;
use vexel_media::{NoopInjector, SyntheticCapturer};
use vexel_net::framed_io::{read_frame, write_frame, write_stream_kind};
use vexel_net::tls::build_client_config;
use vexel_net::{ClientEvent, HostConfig, HostServer, RemoteClient};
use vexel_proto::{ControlMsg, FileMsg, NodeIdentity, StreamKind, hash_password, random_bytes};

fn start_test_host(
    root: &std::path::Path,
    pw: Option<([u8; 16], [u8; 32])>,
) -> (NodeIdentity, HostServer) {
    let host_id = NodeIdentity::generate().expect("host identity");
    let host = HostServer::start(
        HostConfig {
            identity: host_id.clone(),
            display_name: "Test-Host".to_owned(),
            listen_addr: "127.0.0.1:0".parse().expect("loopback"),
            target_fps: 30,
            password_salt: pw.map(|(s, _)| s),
            password_hash: pw.map(|(_, h)| h),
            allow_keyboard_mouse: true,
            allow_clipboard: true,
            allow_audio: false,
            file_root: root.to_path_buf(),
            capturer_factory: Arc::new(|| Ok(Box::new(SyntheticCapturer::new(160, 120)))),
            injector_factory: Arc::new(|| Ok(Box::new(NoopInjector))),
        },
        &tokio::runtime::Handle::current(),
    )
    .expect("start host");
    (host_id, host)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_quic_end_to_end_session_streams_frames_and_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    std::fs::write(temp.path().join("hello.txt"), b"vexel-quic").expect("write sample");
    let (host_id, host) = start_test_host(temp.path(), None);
    let expected_peer = host_id.peer_id().clone();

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

    let (mut got_connected, mut got_frame, mut got_listing) = (false, false, false);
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
    assert!(got_connected && got_frame && got_listing);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_quic_auth_rejects_wrong_password_and_peer() {
    let temp = tempfile::tempdir().expect("tempdir");
    let salt = random_bytes::<16>().expect("salt");
    let hash = hash_password("top-secret", &salt);
    let (host_id, host) = start_test_host(temp.path(), Some((salt, hash)));
    let expected_peer = host_id.peer_id().clone();

    let (tx_bad, rx_bad) = async_channel::unbounded();
    let _bad = RemoteClient::connect(
        host.local_addr(),
        Some(expected_peer),
        Some("wrong-pw".to_owned()),
        ConnectionTransport::Loopback,
        tx_bad,
        &tokio::runtime::Handle::current(),
    )
    .expect("connect");
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(3), rx_bad.recv())
            .await
            .expect("t")
            .expect("r"),
        ClientEvent::Error(_)
    ));

    let other_peer = NodeIdentity::generate().expect("other").peer_id().clone();
    let (tx_mitm, rx_mitm) = async_channel::unbounded();
    let _mitm = RemoteClient::connect(
        host.local_addr(),
        Some(other_peer),
        Some("top-secret".to_owned()),
        ConnectionTransport::Loopback,
        tx_mitm,
        &tokio::runtime::Handle::current(),
    )
    .expect("connect");
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(3), rx_mitm.recv())
            .await
            .expect("t")
            .expect("r"),
        ClientEvent::Error(_)
    ));
}

async fn open_authed_file_stream(
    addr: std::net::SocketAddr,
    password: &str,
) -> (
    quinn::Endpoint,
    quinn::Connection,
    quinn::SendStream,
    quinn::RecvStream,
    quinn::SendStream,
    quinn::RecvStream,
) {
    let (client_cfg, _) = build_client_config().expect("cfg");
    let mut ep = quinn::Endpoint::client("127.0.0.1:0".parse().expect("addr")).expect("ep");
    ep.set_default_client_config(client_cfg);
    let conn = ep
        .connect(addr, "vexel.peer")
        .expect("connect")
        .await
        .expect("hs");
    let (mut cs, mut cr) = conn.open_bi().await.expect("ctrl");
    write_stream_kind(&mut cs, StreamKind::Control)
        .await
        .expect("kind");
    let _ = read_frame::<ControlMsg>(&mut cr).await.expect("hello");
    let Some(ControlMsg::AuthChallenge { salt, .. }) =
        read_frame::<ControlMsg>(&mut cr).await.expect("challenge")
    else {
        panic!("expected AuthChallenge");
    };
    write_frame(
        &mut cs,
        &ControlMsg::AuthRequest {
            password_digest: Some(hash_password(password, &salt)),
        },
    )
    .await
    .expect("auth req");
    let Some(ControlMsg::AuthResult { accepted: true, .. }) =
        read_frame::<ControlMsg>(&mut cr).await.expect("auth res")
    else {
        panic!("expected accepted");
    };
    let (mut fs, fr) = conn.open_bi().await.expect("file bi");
    write_stream_kind(&mut fs, StreamKind::FileTransfer)
        .await
        .expect("kind");
    (ep, conn, cs, cr, fs, fr)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_quic_file_upload_download_blake3() {
    let temp = tempfile::tempdir().expect("tempdir");
    std::fs::write(temp.path().join("sample.bin"), b"vexel-file-bytes").expect("write");
    let salt = random_bytes::<16>().expect("salt");
    let hash = hash_password("top-secret", &salt);
    let (_, host) = start_test_host(temp.path(), Some((salt, hash)));

    let (_ep, _conn, _cs, _cr, mut fs, mut fr) =
        open_authed_file_stream(host.local_addr(), "top-secret").await;
    write_frame(
        &mut fs,
        &FileMsg::DownloadRequest {
            path: "sample.bin".to_owned(),
        },
    )
    .await
    .expect("dl req");
    assert!(matches!(
        read_frame::<FileMsg>(&mut fr).await.expect("meta"),
        Some(FileMsg::FileMeta {
            total_bytes: 16,
            ..
        })
    ));
    let Some(FileMsg::FileChunk { offset: 0, data }) =
        read_frame::<FileMsg>(&mut fr).await.expect("chunk")
    else {
        panic!("expected FileChunk");
    };
    assert_eq!(data, b"vexel-file-bytes");
    assert!(matches!(
        read_frame::<FileMsg>(&mut fr).await.expect("done"),
        Some(FileMsg::FileDone)
    ));

    let payload = b"uploaded-ok";
    let hex = blake3::hash(payload).to_hex().to_string();
    write_frame(
        &mut fs,
        &FileMsg::UploadStart {
            remote_dir: ".".to_owned(),
            file_name: "up.txt".to_owned(),
            total_bytes: u64::try_from(payload.len()).expect("len"),
            blake3_hex: hex,
        },
    )
    .await
    .expect("up start");
    write_frame(
        &mut fs,
        &FileMsg::FileChunk {
            offset: 0,
            data: payload.to_vec(),
        },
    )
    .await
    .expect("up chunk");
    write_frame(&mut fs, &FileMsg::FileDone)
        .await
        .expect("up done");
    assert!(matches!(
        read_frame::<FileMsg>(&mut fr).await.expect("up ack"),
        Some(FileMsg::FileDone)
    ));
    assert_eq!(
        std::fs::read(temp.path().join("up.txt")).expect("read"),
        payload
    );
}
