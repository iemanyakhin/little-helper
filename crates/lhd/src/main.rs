use std::sync::Arc;

use clap::Parser;

/// Little Helper daemon.
#[derive(Parser)]
#[command(name = "lhd", version)]
struct Args {
    /// Address to listen on (loopback only).
    #[arg(long, env = "LH_LISTEN", default_value = lh_proto::DEFAULT_LISTEN)]
    listen: String,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("LH_LOG").unwrap_or_else(|_| "info".into()),
        )
        .init();
    lh_models::init_tls();
    if let Err(e) = run(Args::parse()).await {
        eprintln!("lhd: {e:#}");
        std::process::exit(1);
    }
}

/// The production model client: presets + `providers.yaml`, OS secret store, ChatGPT sign-in.
fn models(paths: &lh_platform::paths::Paths) -> anyhow::Result<lh_models::Client> {
    use lh_models::auth::chatgpt::{self, ChatgptAuth, Config};
    let registry = lh_models::Registry::load(&paths.config)?;
    let store: Arc<dyn lh_platform::secrets::SecretStore> =
        Arc::from(lh_platform::secrets::default_store()?);
    let auth = Arc::new(ChatgptAuth::new(Config::from_env(paths), store.clone()));
    Ok(lh_models::Client::new(registry, store).with_token_source(chatgpt::NAME, auth))
}

async fn run(args: Args) -> anyhow::Result<()> {
    let addr = lhd::parse_listen(&args.listen)?;
    let paths = lh_platform::paths::current();
    let daemon = lhd::Daemon::open(lhd::Options::new(
        paths.data.clone(),
        paths.config.clone(),
        Arc::new(models(&paths)?),
    ))?;
    let listener = lhd::bind(addr).await?;
    tracing::info!(%addr, version = lh_core::VERSION, data = %paths.data.display(), "lhd listening");
    lhd::serve(listener, daemon.router(), shutdown_signal()).await
}

/// Ctrl-C, or SIGTERM on Unix (sent by launchd/systemd when stopping the service).
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("install SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
    tracing::info!("lhd shutting down");
}
