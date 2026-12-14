mod adapters;
mod agents;
mod api;
mod auth;
mod browse;
mod cli;
mod client;
mod config;
mod error;
mod git;
mod git_api;
mod notify;
mod scripts;
mod server;
mod sessions;
mod status;
mod store;

use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
};

use anyhow::Context;

const USAGE: &str = "usage: helm-core [url | script ...]\n  (no argument)  run the daemon\n  url            print the login link for this browser\n  script         save commands for a project (helm-core script for details)";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Called by launched agents; must be fast and never fail the agent.
    match args.first().map(String::as_str) {
        Some("hook") => {
            client::run_hook();
            return Ok(());
        }
        Some("notify") => {
            client::run_notify(&args);
            return Ok(());
        }
        Some("script") => return cli::run_script(&args[1..]),
        Some("url") | None => {}
        Some(_) => anyhow::bail!(USAGE),
    }

    let config = config::Config::load()?;
    std::fs::create_dir_all(&config.data_dir)
        .with_context(|| format!("cannot create data directory {}", config.data_dir.display()))?;
    let token = auth::load_or_create_token(&config.data_dir)?;
    if args.first().map(String::as_str) == Some("url") {
        // The login URL carries the token: print it on request only, never in the daemon's log.
        println!("http://127.0.0.1:{}/login?token={token}", config.port);
        return Ok(());
    }

    let home = dirs::home_dir().context("no home directory on this system")?;
    let state = api::AppState {
        guard: auth::Guard::new(token, config.port),
        store: Arc::new(store::Store::load(&config.data_dir, home)?),
        sessions: sessions::Manager::load(&config.data_dir)?,
        exe: std::env::current_exe().context("cannot find this executable")?,
        port: config.port,
        data_dir: config.data_dir.clone(),
    };
    state.sessions.spawn_watcher(state.store.clone());

    // Loopback only: the daemon starts processes, so it must not be reachable from the network.
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, config.port));
    let listener = tokio::net::TcpListener::bind(addr).await.with_context(|| {
        format!("cannot listen on {addr}; set HELM_CORE_PORT to use another port")
    })?;
    eprintln!(
        "helm-core {} listening on http://{addr}; run `helm-core url` for the login link (data: {})",
        env!("CARGO_PKG_VERSION"),
        config.data_dir.display()
    );
    axum::serve(listener, server::router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
