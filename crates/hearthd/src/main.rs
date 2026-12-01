use clap::Parser;

/// Hearth daemon.
#[derive(Parser)]
#[command(name = "hearthd", version)]
struct Args {
    /// Address to listen on (loopback only).
    #[arg(long, env = "HEARTH_LISTEN", default_value = hearth_proto::DEFAULT_LISTEN)]
    listen: String,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("HEARTH_LOG")
                .unwrap_or_else(|_| "info".into()),
        )
        .init();
    if let Err(e) = run(Args::parse()).await {
        eprintln!("hearthd: {e:#}");
        std::process::exit(1);
    }
}

async fn run(args: Args) -> anyhow::Result<()> {
    let addr = hearthd::parse_listen(&args.listen)?;
    let listener = hearthd::bind(addr).await?;
    tracing::info!(%addr, version = hearth_core::VERSION, "hearthd listening");
    hearthd::serve(listener, async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
}
