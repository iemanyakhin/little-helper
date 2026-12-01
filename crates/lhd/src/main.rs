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
    if let Err(e) = run(Args::parse()).await {
        eprintln!("lhd: {e:#}");
        std::process::exit(1);
    }
}

async fn run(args: Args) -> anyhow::Result<()> {
    let addr = lhd::parse_listen(&args.listen)?;
    let listener = lhd::bind(addr).await?;
    tracing::info!(%addr, version = lh_core::VERSION, "lhd listening");
    lhd::serve(listener, async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
}
