//! voice-input "Transcribe a file from the CLI": `lh listen` against an in-process daemon
//! over a temp `LH_HOME` with a fake recognizer (and, with `LH_TEST_WHISPER_MODEL`, the real
//! whisper.cpp on a `say -v Milena` recording).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use assert_cmd::Command;
use lh_proto::InboxItem;
use lh_proto::voice::SttResult;
use lh_voice::models::ModelSpec;
use lh_voice::{Request, Transcriber, Transcript, VoiceError};
use predicates::str::contains;

struct Fake;

impl Transcriber for Fake {
    fn transcribe(&self, _: &Path, req: &Request) -> Result<Transcript, VoiceError> {
        Ok(Transcript {
            text: "Купить молоко завтра".into(),
            language: req.language.code().unwrap_or("ru").into(),
        })
    }
    fn loaded(&self) -> bool {
        false
    }
    fn unload(&self) {}
}

struct Env {
    _rt: tokio::runtime::Runtime,
    _daemon: lhd::Daemon,
    url: String,
    home: tempfile::TempDir,
}

const FAKE_MODEL: u64 = 1000;

impl Env {
    /// `engine: None` — the real recognizer of this build with the real model catalog.
    fn start(engine: Option<Arc<dyn Transcriber>>, model_file: Option<&Path>) -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("settings.yaml"),
            "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\n",
        )
        .unwrap();
        let stt = home.path().join("cache/stt");
        std::fs::create_dir_all(&stt).unwrap();
        let fake = engine.is_some();
        if let Some(src) = model_file {
            // an APFS clone on macOS: no extra disk space for the 488 MB model
            let st = std::process::Command::new("cp")
                .args(if cfg!(target_os = "macos") {
                    vec!["-c"]
                } else {
                    vec![]
                })
                .arg(src)
                .arg(stt.join("ggml-small.bin"))
                .status()
                .unwrap();
            assert!(st.success());
        }
        let registry = lh_models::Registry::load(&config).unwrap();
        let models =
            lh_models::Client::new(registry, Arc::new(lh_platform::secrets::MemoryStore::new()));
        let (daemon, addr) = rt.block_on(async {
            let mut o =
                lhd::Options::new(home.path().join("data"), config.clone(), Arc::new(models));
            if let Some(e) = engine {
                o = o.with_stt(e, Some("http://127.0.0.1:9".into()));
            }
            if fake {
                o.stt_catalog = Some(vec![ModelSpec {
                    id: "small",
                    file: "ggml-small.bin",
                    bytes: FAKE_MODEL,
                    sha256: "0000000000000000000000000000000000000000000000000000000000000000",
                }]);
            }
            let d = lhd::Daemon::open(o).unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            (d, a)
        });
        Env {
            _rt: rt,
            _daemon: daemon,
            url: format!("http://{addr}"),
            home,
        }
    }

    fn with_fake_model(&self) {
        std::fs::write(
            self.home.path().join("cache/stt/ggml-small.bin"),
            vec![0u8; FAKE_MODEL as usize],
        )
        .unwrap();
    }

    fn lh(&self) -> Command {
        let mut c = Command::cargo_bin("lh").unwrap();
        c.env("LH_HOME", self.home.path())
            .env("LH_SECRET_STORE", "memory")
            .env("LH_DAEMON", &self.url)
            .env("LH_LANG", "ru")
            .env_remove(lh_proto::API_TOKEN_ENV)
            .env_remove("XDG_CONFIG_HOME");
        c
    }

    fn wav(&self) -> PathBuf {
        let s: Vec<f32> = (0..16_000)
            .map(|i| (i as f32 / 16_000.0 * 220.0 * std::f32::consts::TAU).sin() * 0.3)
            .collect();
        let p = self.home.path().join("note.wav");
        std::fs::write(&p, lh_voice::audio::wav_bytes(&s, 16_000, 1)).unwrap();
        p
    }
}

/// voice-input "Transcribe a file from the CLI".
#[test]
fn transcribe_a_file_from_the_cli() {
    let e = Env::start(Some(Arc::new(Fake)), None);
    e.with_fake_model();
    let wav = e.wav();
    e.lh()
        .args(["listen", "--file"])
        .arg(&wav)
        .assert()
        .success()
        .stdout(contains("Купить молоко завтра"))
        .stderr(contains("язык: ru"));
    let out = e
        .lh()
        .args(["listen", "--language", "en", "--json", "--file"])
        .arg(&wav)
        .assert()
        .success();
    let r: SttResult = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(r.language, "en");
    assert_eq!(r.engine, "local/whisper");
    // the recording file itself is the user's: left where it was
    assert!(wav.exists());
}

/// voice-input "Transcribe a file from the CLI": --capture goes through the capture path.
#[test]
fn listen_capture_suggests_the_date() {
    let e = Env::start(Some(Arc::new(Fake)), None);
    e.with_fake_model();
    let wav = e.wav();
    e.lh()
        .args(["listen", "--capture", "--file"])
        .arg(&wav)
        .assert()
        .success()
        .stdout(contains("Сохранено во «Входящие»"))
        .stdout(contains("(\"завтра\")"));
    let out = e.lh().args(["inbox", "list", "--json"]).assert().success();
    let items: Vec<InboxItem> = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].source.channel, "cli");
    assert_eq!(items[0].source.reference.as_deref(), Some("voice"));
}

/// voice-input "Recording before the model is downloaded" in the CLI.
#[test]
fn listen_without_model_names_the_download_command() {
    let e = Env::start(Some(Arc::new(Fake)), None);
    let wav = e.wav();
    e.lh()
        .args(["listen", "--file"])
        .arg(&wav)
        .assert()
        .failure()
        .stderr(contains("не скачана"))
        .stderr(contains("lh listen --download"));
    e.lh()
        .args(["listen"])
        .assert()
        .failure()
        .stderr(contains("--file"));
}

/// The real whisper.cpp on a synthesized Russian phrase with a date (set
/// `LH_TEST_WHISPER_MODEL=/path/ggml-small.bin`; needs macOS `say`).
#[test]
fn real_whisper_transcribes_say_milena() {
    let Some(model) = std::env::var_os("LH_TEST_WHISPER_MODEL").map(PathBuf::from) else {
        eprintln!("skipped: LH_TEST_WHISPER_MODEL not set");
        return;
    };
    let e = Env::start(None, Some(&model));
    let wav = e.home.path().join("milena.wav");
    let st = std::process::Command::new("say")
        .args(["-v", "Milena", "-o"])
        .arg(&wav)
        .args([
            "--file-format=WAVE",
            "--data-format=LEI16@16000",
            "Записать к стоматологу в пятницу после обеда",
        ])
        .status()
        .unwrap();
    assert!(st.success());
    let out = e
        .lh()
        .args(["listen", "--capture", "--json", "--file"])
        .arg(&wav)
        .assert()
        .success();
    let it: InboxItem = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let low = it.text.to_lowercase();
    assert!(low.contains("пятниц"), "{}", it.text);
    assert!(it.suggested_due.is_some(), "{it:?}");
}
