//! `hearth` CLI (spec: cli-doctor).

mod doctor;

use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "hearth", version, about = "Hearth personal agent CLI")]
struct Cli {
    /// Base URL of the Hearth daemon.
    #[arg(
        long,
        global = true,
        env = "HEARTH_DAEMON",
        default_value = "http://127.0.0.1:38470"
    )]
    daemon: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check that this machine is ready for Hearth.
    Doctor {
        /// Print a JSON report instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Show whether the daemon is running.
    Status,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Doctor { json } => doctor::run(&cli.daemon, json).await,
        Command::Status => status(&cli.daemon).await,
    }
}

pub(crate) fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .connect_timeout(Duration::from_secs(2))
        .build()
        .expect("http client")
}

pub(crate) async fn fetch_health(base: &str) -> anyhow::Result<hearth_proto::Health> {
    let url = format!("{}/v1/health", base.trim_end_matches('/'));
    Ok(http()
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}

async fn status(base: &str) -> ExitCode {
    match fetch_health(base).await {
        Ok(h) => {
            println!(
                "hearthd {} running (api {}, {}), uptime {}s",
                h.version, h.api, h.os, h.uptime_s
            );
            ExitCode::SUCCESS
        }
        Err(_) => {
            println!("hearthd is not running at {base}. Start it with: hearthd");
            ExitCode::from(2)
        }
    }
}
