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

fn main() {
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
    // The daemon runs on its own thread; on macOS the main thread serves the main run loop so
    // that EventKit can deliver change notifications (change fix-known-issues-2026-12).
    lh_platform::calendar::run_with_main_run_loop(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("lhd: cannot start the async runtime: {e}");
                return 1;
            }
        };
        let r = rt.block_on(run(args));
        rt.shutdown_timeout(std::time::Duration::from_secs(10));
        match r {
            Ok(()) => 0,
            Err(e) => {
                if to_file {
                    tracing::error!("lhd: {e:#}");
                }
                eprintln!("lhd: {e:#}");
                1
            }
        }
    })
}

type Store = Arc<dyn lh_platform::secrets::SecretStore>;

/// The production model client: presets + `providers.yaml`, the daemon's secret store, ChatGPT
/// sign-in.
fn models(
    paths: &lh_platform::paths::Paths,
    store: Store,
) -> anyhow::Result<(
    lh_models::Client,
    Arc<lh_models::auth::chatgpt::ChatgptAuth>,
)> {
    use lh_models::auth::chatgpt::{self, ChatgptAuth, Config};
    let registry = lh_models::Registry::load(&paths.config)?;
    let auth = Arc::new(ChatgptAuth::new(Config::from_env(paths), store.clone()));
    let client =
        lh_models::Client::new(registry, store).with_token_source(chatgpt::NAME, auth.clone());
    Ok((client, auth))
}

/// Accounts that older versions stored as separate items and the daemon knows at start: the
/// Telegram token, every `keychain:` provider key and the ChatGPT token records. They are
/// migrated into the vault at start (others on first use).
fn legacy_accounts(paths: &lh_platform::paths::Paths) -> Vec<String> {
    let mut out = vec![lhd::telegram::ACCOUNT.to_string()];
    if let Ok(r) = lh_models::Registry::load(&paths.config) {
        out.extend(r.iter().filter_map(|p| match &p.key {
            lh_models::KeySource::Keychain(a) => Some(a.clone()),
            _ => None,
        }));
    }
    if let Ok(a) = lh_models::auth::chatgpt::store::Accounts::load(&paths.config) {
        out.extend(
            a.chatgpt
                .iter()
                .map(|c| lh_models::auth::chatgpt::store::secret_account(&c.client_id)),
        );
    }
    out.sort();
    out.dedup();
    out
}

/// Read the secret vault once (and migrate old per-secret items) in the background: on macOS
/// this is where a new build's single Keychain approval is asked for.
fn load_secrets(store: Store, accounts: Vec<String>) {
    tokio::task::spawn_blocking(move || match store.load(&accounts) {
        Ok(()) => {
            if let Some(v) = store.vault_status() {
                tracing::info!(
                    items = v.items,
                    migrated = ?v.migrated,
                    legacy_left = ?v.legacy_left,
                    "secret vault loaded"
                );
            }
        }
        Err(e) => tracing::warn!("cannot load the secret vault: {e}"),
    });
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
    // One store for the whole daemon: the vault item is read once and shared.
    let secrets: Store = Arc::from(lh_platform::secrets::default_store()?);
    load_secrets(secrets.clone(), legacy_accounts(&paths));
    let (client, chatgpt) = models(&paths, secrets.clone())?;
    let daemon = lhd::Daemon::open(
        lhd::Options::new(paths.data.clone(), paths.config.clone(), Arc::new(client))
            .with_codex_auth(Arc::new(lhd::codex::SiwcAuth(chatgpt.clone())))
            // sign-in started from the app: the daemon opens the browser (add-onboarding-wizard)
            .with_chatgpt(
                chatgpt,
                Arc::new(|url: &str| {
                    if let Err(e) = lh_platform::browser::open(url) {
                        tracing::warn!("cannot open the browser for ChatGPT sign-in: {e}");
                    }
                }),
            )
            .with_cache(paths.cache.clone())
            .with_tools(lhd::tools::Registry::standard(tool_env.clone()))
            .with_fs_env(tool_env)
            .with_scheduler()
            .with_telegram()
            .with_telegram_config(lhd::telegram::Config::system(secrets.clone()))
            // EventKit is touched only by `lh calendar connect eventkit` and by reads of a
            // connected account (add-calendar-read design §4).
            .with_calendar(lhd::calendar::Backends::system(secrets)),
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
