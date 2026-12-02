use std::sync::Arc;

use clap::Parser;

/// Little Helper daemon.
#[derive(Parser)]
#[command(name = "lhd", version)]
struct Args {
    /// Address to listen on (loopback only).
    #[arg(long, env = "LH_LISTEN", default_value = lh_proto::DEFAULT_LISTEN)]
    listen: String,
    /// Write logs to this file (rotated at 10 MiB, 3 old files kept) instead of stderr.
    #[arg(long)]
    log_file: Option<std::path::PathBuf>,
}

#[tokio::main]
async fn main() {
    let args = Args::parse();
    let filter =
        tracing_subscriber::EnvFilter::try_from_env("LH_LOG").unwrap_or_else(|_| "info".into());
    let to_file = args.log_file.is_some();
    match &args.log_file {
        Some(path) => match lhd::logfile::RotatingFile::open(path) {
            Ok(file) => tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file))
                .init(),
            Err(e) => {
                eprintln!("lhd: cannot open log file {}: {e}", path.display());
                std::process::exit(1);
            }
        },
        None => tracing_subscriber::fmt().with_env_filter(filter).init(),
    }
    lh_models::init_tls();
    if let Err(e) = run(args).await {
        if to_file {
            tracing::error!("lhd: {e:#}");
        }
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
    let tool_env = Arc::new(lhd::tools::ToolEnv::system(paths.clone()));
    if let Err(e) = &tool_env.sandbox {
        tracing::warn!("shell_run disabled: {e}");
    }
    let today = jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .date();
    let removed = lhd::tools::fs::cleanup_backups(&paths.cache, today);
    if removed > 0 {
        tracing::info!(folders = removed, "removed file backups older than 7 days");
    }
    let daemon = lhd::Daemon::open(
        lhd::Options::new(
            paths.data.clone(),
            paths.config.clone(),
            Arc::new(models(&paths)?),
        )
        .with_cache(paths.cache.clone())
        .with_tools(lhd::tools::Registry::standard(tool_env.clone()))
        .with_fs_env(tool_env)
        .with_scheduler()
        .with_telegram()
        .with_telegram_config(lhd::telegram::Config::system(Arc::from(
            lh_platform::secrets::default_store()?,
        )))
        // EventKit is touched only by `lh calendar connect eventkit` and by reads of a
        // connected account (add-calendar-read design §4).
        .with_calendar(lhd::calendar::Backends::system(Arc::from(
            lh_platform::secrets::default_store()?,
        ))),
    )?;
    // Install signal handlers before the port opens, so a SIGTERM that arrives right after
    // the service becomes reachable is handled instead of killing the process.
    let shutdown = shutdown_signal()?;
    let listener = lhd::bind(addr).await?;
    tracing::info!(%addr, version = lh_core::VERSION, data = %paths.data.display(), "lhd listening");
    lhd::serve(listener, daemon.router(), shutdown).await?;
    daemon.shutdown().await;
    Ok(())
}

/// Ctrl-C, or SIGTERM on Unix (sent by launchd/systemd when stopping the service).
/// Handlers are registered when this is called; the returned future resolves on a signal.
fn shutdown_signal() -> anyhow::Result<impl std::future::Future<Output = ()> + Send + 'static> {
    #[cfg(unix)]
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    Ok(async move {
        #[cfg(unix)]
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
        #[cfg(not(unix))]
        let _ = tokio::signal::ctrl_c().await;
        tracing::info!("lhd shutting down");
    })
}
