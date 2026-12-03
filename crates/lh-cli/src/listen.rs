//! `lh listen --file x.wav`: recognize a recording (spec: voice-input, "Transcribe a file
//! from the CLI"). `--download` fetches the speech model first, `--capture` sends the text to
//! the Inbox through the normal capture path (dates included).

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use lh_client::voice::audio_mime;
use lh_client::{Daemon, Error as Failure};
use lh_core::tr;
use lh_proto::voice::{STT_DOWNLOADING, STT_FAILED, STT_READY, SttModelStatus};
use lh_proto::{InboxSource, NewInboxItem};

use crate::chat::report;
use crate::lang::{Lang, t};

pub struct ListenArgs {
    pub file: Option<PathBuf>,
    pub language: Option<String>,
    pub project: Option<String>,
    pub capture: bool,
    pub download: bool,
    pub json: bool,
}

fn mb(b: u64) -> u64 {
    b.div_ceil(1_000_000)
}

/// Download the model of the settings, printing progress to stderr.
async fn download(d: &Daemon, l: Lang) -> Result<SttModelStatus, Failure> {
    let mut s = d.stt_model().await?;
    if s.state == STT_READY {
        return Ok(s);
    }
    s = d.stt_model_download(None).await?;
    let mut last = u64::MAX;
    while s.state == STT_DOWNLOADING {
        let pct = (s.downloaded * 100).checked_div(s.total).unwrap_or(0);
        if pct != last {
            eprint!(
                "\r{}",
                tr!(
                    l,
                    "cli.listen.downloading",
                    model = s.model,
                    pct = pct,
                    done = mb(s.downloaded),
                    total = mb(s.total)
                )
            );
            last = pct;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        s = d.stt_model().await?;
    }
    eprintln!();
    if s.state == STT_FAILED {
        return Err(Failure::Other(
            s.error.clone().unwrap_or_else(|| "download failed".into()),
        ));
    }
    eprintln!(
        "{}",
        tr!(l, "cli.listen.downloaded", model = s.model, dir = s.dir)
    );
    Ok(s)
}

pub async fn listen(base: &str, a: ListenArgs) -> ExitCode {
    let audio = match &a.file {
        Some(f) => match std::fs::read(f) {
            Ok(b) => Some(b),
            Err(e) => {
                eprintln!("error: cannot read {}: {e}", f.display());
                return ExitCode::from(1);
            }
        },
        None if a.download => None,
        None => {
            eprintln!("error: give a recording with --file <x.wav>, or --download for the model");
            return ExitCode::from(1);
        }
    };
    let d = Daemon::from_env(base);
    let r = async {
        let l = crate::lang::get(&d).await;
        if a.download {
            download(&d, l).await?;
        }
        let Some(audio) = audio else {
            return Ok(ExitCode::SUCCESS);
        };
        let name = a
            .file
            .as_ref()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let res = d
            .stt(
                audio,
                audio_mime(&name),
                a.language.as_deref(),
                a.project.as_deref(),
            )
            .await?;
        if a.json && !a.capture {
            println!("{}", serde_json::to_string_pretty(&res).expect("json"));
            return Ok(ExitCode::SUCCESS);
        }
        if res.text.is_empty() {
            eprintln!("{}", t(l, "cli.listen.empty"));
            return Ok(ExitCode::from(1));
        }
        if !a.capture {
            println!("{}", res.text);
            eprintln!(
                "{}",
                tr!(
                    l,
                    "cli.listen.meta",
                    lang = res.language,
                    secs = format!("{:.1}", res.duration_ms as f64 / 1000.0),
                    ms = res.elapsed_ms
                )
            );
            return Ok(ExitCode::SUCCESS);
        }
        // the same capture as `lh capture`, marked as dictated
        let it = d
            .capture(&NewInboxItem {
                text: res.text.clone(),
                source: Some(InboxSource {
                    channel: "cli".into(),
                    reference: Some("voice".into()),
                }),
                attachments: vec![],
            })
            .await?;
        if a.json {
            println!("{}", serde_json::to_string_pretty(&it).expect("json"));
            return Ok(ExitCode::SUCCESS);
        }
        println!("{}", res.text);
        println!("{}", tr!(l, "cli.capture.done", id = it.id));
        if let Some(s) = &it.suggested_due
            && let Some(disp) = &s.display
        {
            println!(
                "{}",
                tr!(
                    l,
                    "cli.capture.suggested",
                    due = format!("{disp} (\"{}\")", s.text)
                )
            );
        }
        Ok::<_, Failure>(ExitCode::SUCCESS)
    }
    .await;
    match r {
        Ok(c) => c,
        Err(f) => report(f, d.base()),
    }
}
