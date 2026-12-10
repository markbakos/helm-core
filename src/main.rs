mod config;
mod server;

use std::net::{Ipv4Addr, SocketAddr};

use anyhow::Context;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = config::Config::load()?;
    std::fs::create_dir_all(&config.data_dir)
        .with_context(|| format!("cannot create data directory {}", config.data_dir.display()))?;

    // Loopback only: the daemon will start processes, so it must not be reachable from the network.
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, config.port));
    let listener = tokio::net::TcpListener::bind(addr).await.with_context(|| {
        format!("cannot listen on {addr}; set HELM_CORE_PORT to use another port")
    })?;

    eprintln!(
        "helm-core {} listening on http://{addr} (data: {})",
        env!("CARGO_PKG_VERSION"),
        config.data_dir.display()
    );
    axum::serve(listener, server::router())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
