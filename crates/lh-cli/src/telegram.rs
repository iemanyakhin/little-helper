//! `lh telegram status|pair|unpair|test` (spec: cli-telegram).

use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::Subcommand;
use lh_client::{Daemon, Error as Failure};
use lh_proto::telegram::TelegramStatus;

use crate::chat::report;
use crate::lang::{Lang, t};
use lh_core::tr;

#[derive(Subcommand)]
pub enum TelegramCommand {
    /// Whether the bot is on, its username, the paired chat and the poller state.
    Status {
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Pair your Telegram chat: prints a one-time code (10 minutes) and waits for /start <code>.
    Pair {
        /// Print the code and return without waiting.
        #[arg(long)]
        no_wait: bool,
    },
    /// Forget the paired chat (the bot then ignores everyone).
    Unpair,
    /// Send a test message to the paired chat.
    Test,
}

/// How long `pair` waits (the code's lifetime).
const PAIR_WAIT: Duration = Duration::from_secs(10 * 60);

fn print_status(s: &TelegramStatus, zone: &jiff::tz::TimeZone, l: Lang) {
    println!(
        "Telegram: {}",
        if s.enabled {
            t(l, "cli.telegram.on")
        } else {
            t(l, "cli.telegram.off")
        }
    );
    let bot = t(l, "cli.telegram.bot");
    match (&s.bot, &s.bot_error) {
        (Some(b), _) => println!("{bot}: @{}", b.username),
        (None, Some(e)) => println!("{bot}: {} — {e}", t(l, "cli.telegram.unknown")),
        (None, None) => println!("{bot}: {}", t(l, "cli.telegram.unknown")),
    }
    let owner = t(l, "cli.telegram.owner");
    match &s.owner {
        Some(o) => println!(
            "{owner}: {}",
            tr!(
                l,
                "cli.telegram.owner_line",
                name = o.name,
                chat = o.chat_id,
                at = crate::localtime::minutes(&o.paired_at, zone)
            )
        ),
        None if s.pairing_pending => {
            println!("{owner}: {}", t(l, "cli.telegram.not_paired_pending"))
        }
        None => println!("{owner}: {}", t(l, "cli.telegram.not_paired")),
    }
    let polling = if s.polling {
        t(l, "cli.telegram.running")
    } else if !s.enabled {
        t(l, "cli.telegram.stopped_off")
    } else if !s.token_set {
        t(l, "cli.telegram.stopped_token")
    } else {
        t(l, "cli.telegram.starting")
    };
    println!("{}: {polling}", t(l, "cli.telegram.polling"));
    if let Some(e) = &s.last_error {
        println!("{}: {e}", t(l, "cli.telegram.last_error"));
    }
}

pub async fn run(base: &str, cmd: TelegramCommand) -> ExitCode {
    let d = Daemon::from_env(base);
    let r: Result<ExitCode, Failure> = async {
        let json_out = matches!(cmd, TelegramCommand::Status { json: true });
        let l = if json_out {
            Lang::default()
        } else {
            crate::lang::get(&d).await
        };
        match cmd {
            TelegramCommand::Status { json } => {
                let s = d.telegram_status().await?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&s).expect("json"));
                } else {
                    let zone = crate::localtime::user_zone(&d).await;
                    print_status(&s, &zone, l);
                }
                Ok(ExitCode::SUCCESS)
            }
            TelegramCommand::Pair { no_wait } => {
                let p = d.telegram_pair().await?;
                match &p.bot_username {
                    Some(u) => {
                        println!(
                            "{}",
                            tr!(l, "cli.telegram.open_link", bot = u, code = p.code)
                        );
                        println!("{}", tr!(l, "cli.telegram.or_send", bot = u, code = p.code));
                    }
                    None => println!("{}", tr!(l, "cli.telegram.send", code = p.code)),
                }
                println!("{}", t(l, "cli.telegram.code_once"));
                if no_wait {
                    return Ok(ExitCode::SUCCESS);
                }
                println!("{}", t(l, "cli.telegram.waiting"));
                let end = Instant::now() + PAIR_WAIT;
                while Instant::now() < end {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    let s = d.telegram_status().await?;
                    if let Some(o) = s.owner {
                        println!(
                            "{}",
                            tr!(l, "cli.telegram.paired", name = o.name, chat = o.chat_id)
                        );
                        return Ok(ExitCode::SUCCESS);
                    }
                    if !s.pairing_pending {
                        eprintln!("error: {}", t(l, "cli.telegram.code_void"));
                        return Ok(ExitCode::from(1));
                    }
                }
                eprintln!("error: {}", t(l, "cli.telegram.timeout"));
                Ok(ExitCode::from(1))
            }
            TelegramCommand::Unpair => {
                if d.telegram_unpair().await? {
                    println!("{}", t(l, "cli.telegram.unpaired"));
                } else {
                    println!("{}", t(l, "cli.telegram.nothing_to_unpair"));
                }
                Ok(ExitCode::SUCCESS)
            }
            TelegramCommand::Test => {
                let s = d.telegram_test().await?;
                println!("{}", tr!(l, "cli.telegram.test_sent", chat = s.chat_id));
                Ok(ExitCode::SUCCESS)
            }
        }
    }
    .await;
    match r {
        Ok(c) => c,
        Err(f) => report(f, d.base()),
    }
}
