//! `lh telegram status|pair|unpair|test` (spec: cli-telegram).

use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::Subcommand;
use lh_client::{Daemon, Error as Failure};
use lh_proto::telegram::TelegramStatus;

use crate::chat::report;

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

fn print_status(s: &TelegramStatus, zone: &jiff::tz::TimeZone) {
    println!(
        "Telegram: {}",
        if s.enabled {
            "on"
        } else {
            "off (lh telegram pair turns it on)"
        }
    );
    match (&s.bot, &s.bot_error) {
        (Some(b), _) => println!("Bot: @{}", b.username),
        (None, Some(e)) => println!("Bot: unknown — {e}"),
        (None, None) => println!("Bot: unknown"),
    }
    match &s.owner {
        Some(o) => println!(
            "Owner: {} (chat {}, paired {})",
            o.name,
            o.chat_id,
            crate::localtime::minutes(&o.paired_at, zone)
        ),
        None if s.pairing_pending => {
            println!("Owner: not paired (a pairing code is waiting for /start <code>)")
        }
        None => println!("Owner: not paired (lh telegram pair)"),
    }
    let polling = if s.polling {
        "running".to_string()
    } else if !s.enabled {
        "stopped (Telegram is off)".to_string()
    } else if !s.token_set {
        "stopped (no bot token: lh secret set telegram)".to_string()
    } else {
        "starting".to_string()
    };
    println!("Polling: {polling}");
    if let Some(e) = &s.last_error {
        println!("Last error: {e}");
    }
}

pub async fn run(base: &str, cmd: TelegramCommand) -> ExitCode {
    let d = Daemon::from_env(base);
    let r: Result<ExitCode, Failure> = async {
        match cmd {
            TelegramCommand::Status { json } => {
                let s = d.telegram_status().await?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&s).expect("json"));
                } else {
                    let zone = crate::localtime::user_zone(&d).await;
                    print_status(&s, &zone);
                }
                Ok(ExitCode::SUCCESS)
            }
            TelegramCommand::Pair { no_wait } => {
                let p = d.telegram_pair().await?;
                match &p.bot_username {
                    Some(u) => {
                        println!("Open https://t.me/{u}?start={} and press Start,", p.code);
                        println!("or send this to @{u}: /start {}", p.code);
                    }
                    None => println!("Send this to your bot: /start {}", p.code),
                }
                println!("The code works once, for 10 minutes.");
                if no_wait {
                    return Ok(ExitCode::SUCCESS);
                }
                println!("Waiting for the message… (Ctrl-C to stop)");
                let end = Instant::now() + PAIR_WAIT;
                while Instant::now() < end {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    let s = d.telegram_status().await?;
                    if let Some(o) = s.owner {
                        println!("Paired with {} (chat {}).", o.name, o.chat_id);
                        return Ok(ExitCode::SUCCESS);
                    }
                    if !s.pairing_pending {
                        eprintln!("error: the code is no longer valid; run lh telegram pair again");
                        return Ok(ExitCode::from(1));
                    }
                }
                eprintln!("error: no /start <code> within 10 minutes; run lh telegram pair again");
                Ok(ExitCode::from(1))
            }
            TelegramCommand::Unpair => {
                if d.telegram_unpair().await? {
                    println!("Unpaired: the bot ignores every chat until you pair again.");
                } else {
                    println!("Nothing to unpair: no chat is paired.");
                }
                Ok(ExitCode::SUCCESS)
            }
            TelegramCommand::Test => {
                let s = d.telegram_test().await?;
                println!("Test message sent to chat {}.", s.chat_id);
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
