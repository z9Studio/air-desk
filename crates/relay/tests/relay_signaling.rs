use std::net::SocketAddr;
use std::time::Duration;

use vexel_net::RelayClient;
use vexel_proto::NodeIdentity;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_relay_signed_register_and_lookup() {
    let listener = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind probe");
    let relay_addr: SocketAddr = listener.local_addr().expect("local addr");
    drop(listener);

    let server_task = tokio::spawn(async move {
        let _ = vexel_relay::run_relay_server(relay_addr).await;
    });

    tokio::time::sleep(Duration::from_millis(80)).await;

    let host_id = NodeIdentity::generate().expect("host id");
    let client = RelayClient::new(relay_addr).expect("relay client");
    let observed_ip = client
        .register(&host_id, 4242, "Studio-Mac")
        .await
        .expect("register");
    assert_ne!(observed_ip, "");

    let found = client
        .lookup(host_id.peer_id())
        .await
        .expect("lookup")
        .expect("peer should be found");
    assert_eq!(found.1, "Studio-Mac");
    assert!(found.0.iter().any(|a| a.ends_with(":4242")));

    server_task.abort();
}
