use std::net::SocketAddr;

use anyhow::Context as _;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let raw_addr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "0.0.0.0:4243".to_owned());
    let bind_addr: SocketAddr = raw_addr
        .parse()
        .with_context(|| format!("invalid bind address '{raw_addr}'"))?;

    vexel_relay::run_relay_server(bind_addr).await
}
