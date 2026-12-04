//! `lh say "<text>"`, `lh say --voices`, `lh say --stop` (spec: cli-say; change add-tts).
//!
//! The daemon reads aloud (same voice, rate and text preparation as the app). By default the
//! command waits until the reading ends and Ctrl-C stops it; `--no-wait` returns at once.

use std::io::Read;
use std::process::ExitCode;
use std::time::Duration;

use lh_client::{Daemon, Error as Failure};
use lh_core::tr;
use lh_proto::speech::{SpeakRequest, SpeechState, SpeechStatus, VoiceList};

use crate::chat::report;
use crate::lang::Lang;

/// How often a waiting `lh say` asks the daemon whether the reading goes on.
const POLL: Duration = Duration::from_millis(200);

#[derive(clap::Args, Debug, Default)]
pub struct SayArgs {
    /// Text to read aloud (Markdown is fine: code, tables and links are skipped); `-` reads stdin.
    pub text: Vec<String>,
    /// Voice for this reading (a name from `lh say --voices`).
    #[arg(long)]
    pub voice: Option<String>,
    /// Words per minute for this reading (80-400; default speech.rate).
    #[arg(long)]
    pub rate: Option<u32>,
    /// List the Russian and English voices.
    #[arg(long, conflicts_with_all = ["text", "stop"])]
    pub voices: bool,
    /// Stop the reading in progress.
    #[arg(long, conflicts_with = "text")]
    pub stop: bool,
    /// Return at once instead of waiting until the reading ends.
    #[arg(long)]
    pub no_wait: bool,
    /// Print JSON.
    #[arg(long)]
    pub json: bool,
}

fn json_out<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

pub async fn run(base: &str, a: SayArgs) -> ExitCode {
    let d = Daemon::from_env(base);
    let l: Lang = crate::lang::get(&d).await;
    let r: Result<ExitCode, Failure> = async {
        if a.voices {
            let v: VoiceList = d.get("/v1/speech/voices").await?;
            if a.json {
                json_out(&v);
            } else if let Some(why) = &v.unavailable {
                println!("{}", tr!(l, "cli.say.no_voices", why = why));
            } else {
                for x in &v.voices {
                    // a Piper voice is named for people and chosen by its id (`--voice piper:…`)
                    if x.id == x.name {
                        println!("{}\t{}", x.lang, x.name);
                    } else {
                        println!("{}\t{}\t{}", x.lang, x.name, x.id);
                    }
                }
            }
            return Ok(ExitCode::SUCCESS);
        }
        if a.stop {
            let s: SpeechStatus = d.post("/v1/speech/stop", &serde_json::json!({})).await?;
            if a.json {
                json_out(&s);
            } else {
                println!("{}", tr!(l, "cli.say.stopped"));
            }
            return Ok(ExitCode::SUCCESS);
        }
        let text = if a.text.len() == 1 && a.text[0] == "-" {
            let mut s = String::new();
            let _ = std::io::stdin().read_to_string(&mut s);
            s
        } else {
            a.text.join(" ")
        };
        if text.trim().is_empty() {
            eprintln!("{}", tr!(l, "cli.say.need_text"));
            return Ok(ExitCode::from(2));
        }
        speak(&d, l, text, a.voice, a.rate, a.no_wait, a.json).await
    }
    .await;
    r.unwrap_or_else(|f| report(f, d.base()))
}

/// Start reading `text` and, unless `no_wait`, wait for its end (Ctrl-C stops it). Also used
/// by `/say` in `lh chat`.
pub async fn speak(
    d: &Daemon,
    l: Lang,
    text: String,
    voice: Option<String>,
    rate: Option<u32>,
    no_wait: bool,
    json: bool,
) -> Result<ExitCode, Failure> {
    let source = format!("cli:{}", std::process::id());
    let st: SpeechStatus = d
        .post(
            "/v1/speech/speak",
            &SpeakRequest {
                text,
                source: Some(source.clone()),
                voice,
                rate,
            },
        )
        .await?;
    if no_wait {
        if json {
            json_out(&st);
        } else {
            println!("{}", tr!(l, "cli.say.started", n = st.paragraphs));
        }
        return Ok(ExitCode::SUCCESS);
    }
    if !json {
        eprintln!("{}", tr!(l, "cli.say.reading", n = st.paragraphs));
    }
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);
    loop {
        tokio::select! {
            _ = &mut ctrl_c => {
                let s: SpeechStatus = d.post("/v1/speech/stop", &serde_json::json!({})).await?;
                if json { json_out(&s) } else { eprintln!("{}", tr!(l, "cli.say.stopped")) }
                return Ok(ExitCode::from(130));
            }
            _ = tokio::time::sleep(POLL) => {}
        }
        let s: SpeechStatus = d.get("/v1/speech").await?;
        if s.source.as_deref() != Some(source.as_str()) {
            if !json {
                eprintln!("{}", tr!(l, "cli.say.replaced"));
            }
            return Ok(ExitCode::SUCCESS);
        }
        if s.state == SpeechState::Idle {
            if json {
                json_out(&s);
            }
            if let Some(e) = &s.error {
                eprintln!("{e}");
                return Ok(ExitCode::FAILURE);
            }
            return Ok(ExitCode::SUCCESS);
        }
    }
}
