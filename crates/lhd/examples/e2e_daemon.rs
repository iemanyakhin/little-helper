//! Scratch daemon for the end-to-end smoke run (`scripts/e2e-smoke.sh`); test only.
//!
//! ```text
//! e2e_daemon serve --home <dir> [--listen 127.0.0.1:0] [--addr-file <file>] [--stt-text <text>]
//! e2e_daemon fixtures <dir>
//! e2e_daemon wav <file>
//! ```
//!
//! `serve` runs `lhd` over `<dir>` (like `LH_HOME=<dir>`) with the offline scripted model
//! (`lhd::testing::EchoModel`), fake voices and a fake speech recognizer, prints
//! `listening http://<addr>` (and writes the URL to `--addr-file`), and serves until SIGINT or
//! SIGTERM. Nothing leaves the machine and no OS secret store is touched.
//! `fixtures` writes a small project of generated office files (XLSX, DOCX, PPTX, PDF, CSV,
//! notes) into `<dir>`. `wav` writes one second of a 220 Hz tone (16 kHz mono WAV): a recording
//! for `lh listen`, whose fake recognizer hears the `--stt-text` whatever is in it.

use std::path::PathBuf;

fn usage() -> ! {
    eprintln!(
        "usage: e2e_daemon serve --home <dir> [--listen 127.0.0.1:0] [--addr-file <file>] [--stt-text <text>]\n       e2e_daemon fixtures <dir>\n       e2e_daemon wav <file>"
    );
    std::process::exit(2)
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("fixtures") => {
            let dir = PathBuf::from(args.next().unwrap_or_else(|| usage()));
            for name in lh_office::fixtures::sample_project(&dir)? {
                println!("{}", dir.join(name).display());
            }
            Ok(())
        }
        Some("wav") => {
            let file = PathBuf::from(args.next().unwrap_or_else(|| usage()));
            let tone: Vec<f32> = (0..16_000)
                .map(|i| (i as f32 / 16_000.0 * 220.0 * std::f32::consts::TAU).sin() * 0.3)
                .collect();
            std::fs::write(&file, lh_voice::audio::wav_bytes(&tone, 16_000, 1))?;
            Ok(())
        }
        Some("serve") => {
            let mut home = None;
            let mut listen = "127.0.0.1:0".to_string();
            let mut addr_file = None;
            let mut stt_text = lhd::testing::FAKE_STT_TEXT.to_string();
            while let Some(a) = args.next() {
                let mut value = || args.next().unwrap_or_else(|| usage());
                match a.as_str() {
                    "--home" => home = Some(PathBuf::from(value())),
                    "--listen" => listen = value(),
                    "--addr-file" => addr_file = Some(PathBuf::from(value())),
                    "--stt-text" => stt_text = value(),
                    _ => usage(),
                }
            }
            let home = home.unwrap_or_else(|| usage());
            serve(home, &listen, addr_file, &stt_text)
        }
        _ => usage(),
    }
}

fn serve(
    home: PathBuf,
    listen: &str,
    addr_file: Option<PathBuf>,
    stt_text: &str,
) -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("LH_LOG").unwrap_or_else(|_| "warn".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let addr = lhd::parse_listen(listen)?;
        let d = lhd::testing::spawn_e2e(&home, addr, stt_text).await?;
        let url = d.base();
        if let Some(f) = addr_file {
            std::fs::write(f, &url)?;
        }
        println!("listening {url}");
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
        drop(d);
        anyhow::Ok(())
    })?;
    rt.shutdown_timeout(std::time::Duration::from_secs(5));
    Ok(())
}
