//! Voice input over HTTP (spec: voice-input; change add-voice-input): model download with
//! progress and SHA-256, routing class `stt` and project privacy, upload formats, audio never
//! kept on disk, dictated dates through the normal capture path, vocabulary, idle unload.

use crate::common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::routing::get;
use common::Harness;
use lh_proto::InboxItem;
use lh_proto::routing::RoutingView;
use lh_proto::voice::{SttModelStatus, SttResult};
use lh_voice::models::ModelSpec;
use lh_voice::{Language, Request, Transcriber, Transcript, VoiceError};
use serde_json::json;

/// 2026-12-01T09:48 Europe/Moscow (Tuesday).
fn tuesday_us() -> i64 {
    "2026-12-01T06:48:00Z"
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_microsecond()
}

#[derive(Debug, Clone)]
struct Seen {
    language: Language,
    prompt: String,
    samples: usize,
    model: PathBuf,
}

/// A recognizer that answers a fixed text and records what it was asked.
#[derive(Default)]
struct FakeStt {
    reply: Mutex<String>,
    seen: Mutex<Vec<Seen>>,
    loaded: AtomicBool,
}

impl Transcriber for FakeStt {
    fn transcribe(&self, model: &Path, req: &Request) -> Result<Transcript, VoiceError> {
        if !model.exists() {
            return Err(VoiceError::Model(format!("{} missing", model.display())));
        }
        self.loaded.store(true, Ordering::SeqCst);
        if req.prompt.is_none() {
            // the warm-up after a download
            return Ok(Transcript {
                text: String::new(),
                language: "ru".into(),
            });
        }
        self.seen.lock().unwrap().push(Seen {
            language: req.language,
            prompt: req.prompt.clone().unwrap_or_default(),
            samples: req.pcm.samples.len(),
            model: model.to_path_buf(),
        });
        Ok(Transcript {
            text: self.reply.lock().unwrap().clone(),
            language: req.language.code().unwrap_or("ru").into(),
        })
    }
    fn loaded(&self) -> bool {
        self.loaded.load(Ordering::SeqCst)
    }
    fn unload(&self) {
        self.loaded.store(false, Ordering::SeqCst);
    }
}

/// The fake model file the test server hands out.
const MODEL_BYTES: usize = 300_000;

fn model_body() -> Vec<u8> {
    (0..MODEL_BYTES).map(|i| (i % 251) as u8).collect()
}

fn sha256_hex(b: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, b)
        .as_ref()
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

fn catalog(sha: &str) -> Vec<ModelSpec> {
    vec![ModelSpec {
        id: "small",
        file: "ggml-small.bin",
        bytes: MODEL_BYTES as u64,
        sha256: Box::leak(sha.to_string().into_boxed_str()),
    }]
}

/// Serves `/ggml-small.bin` slowly enough to watch the progress.
async fn model_server() -> String {
    let app = axum::Router::new().route(
        "/ggml-small.bin",
        get(|| async {
            let chunks: Vec<Result<Vec<u8>, std::io::Error>> = model_body()
                .chunks(50_000)
                .map(|c| Ok(c.to_vec()))
                .collect();
            let s = futures::stream::iter(chunks).then(|c| async move {
                tokio::time::sleep(Duration::from_millis(40)).await;
                c
            });
            axum::body::Body::from_stream(s)
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    format!("http://{addr}")
}

use futures::StreamExt;

struct Voice {
    h: Harness,
    stt: Arc<FakeStt>,
}

async fn start_with(settings_extra: &str, sha: Option<&str>, policy: Option<&str>) -> Voice {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(
        home.join("config/settings.yaml"),
        format!(
            "memory:\n  engine: sqlite\n  extract: false\ntime:\n  tz: Europe/Moscow\nprojects:\n  root: \"{}\"\n{settings_extra}",
            home.join("Projects").display()
        ),
    )
    .unwrap();
    if let Some(p) = policy {
        std::fs::write(home.join("config/policy.yaml"), p).unwrap();
    }
    let stt = Arc::new(FakeStt::default());
    *stt.reply.lock().unwrap() = "Позвонить Ивану послезавтра в десять утра".into();
    let url = model_server().await;
    let sha = sha
        .map(str::to_string)
        .unwrap_or_else(|| sha256_hex(&model_body()));
    let (model, calls) = common::fake_model();
    let engine = stt.clone();
    let h = common::start_opts(dir, common::test_tools, model, calls, move |mut o| {
        o.clock = Arc::new(tuesday_us);
        o.stt_catalog = Some(catalog(&sha));
        o.with_stt(engine, Some(url))
    })
    .await;
    Voice { h, stt }
}

async fn start() -> Voice {
    start_with("", None, None).await
}

fn cache(h: &Harness) -> PathBuf {
    h.home.path().join("cache")
}

async fn status(h: &Harness) -> SttModelStatus {
    let r = h.get("/v1/stt/model").send().await.unwrap();
    assert_eq!(r.status(), 200);
    r.json().await.unwrap()
}

async fn download(h: &Harness) -> SttModelStatus {
    let r = h.post("/v1/stt/model").send().await.unwrap();
    assert_eq!(r.status(), 202, "{}", r.text().await.unwrap());
    r.json().await.unwrap()
}

/// Poll until the download ends; returns the progress values seen on the way.
async fn wait_download(h: &Harness) -> (SttModelStatus, Vec<u64>) {
    let mut seen = Vec::new();
    for _ in 0..400 {
        let s = status(h).await;
        if s.state != "downloading" {
            return (s, seen);
        }
        seen.push(s.downloaded);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("download did not finish");
}

fn tone_wav(secs: f32, rate: u32) -> Vec<u8> {
    let s: Vec<f32> = (0..(rate as f32 * secs) as usize)
        .map(|i| (i as f32 / rate as f32 * 220.0 * std::f32::consts::TAU).sin() * 0.3)
        .collect();
    lh_voice::audio::wav_bytes(&s, rate, 1)
}

async fn stt(h: &Harness, query: &str, mime: &str, body: Vec<u8>) -> reqwest::Response {
    h.post(&format!("/v1/stt{query}"))
        .header("content-type", mime)
        .body(body)
        .send()
        .await
        .unwrap()
}

async fn err_code(r: reqwest::Response) -> (u16, String, String) {
    let s = r.status().as_u16();
    let v: serde_json::Value = r.json().await.unwrap();
    (
        s,
        v["error"]["code"].as_str().unwrap_or("").to_string(),
        v["error"]["message"].as_str().unwrap_or("").to_string(),
    )
}

async fn ready(v: &Voice) {
    download(&v.h).await;
    let (s, _) = wait_download(&v.h).await;
    assert_eq!(s.state, "ready", "{s:?}");
}

/// Scenario: Recording before the model is downloaded.
#[tokio::test]
async fn recording_before_the_model_is_downloaded() {
    let v = start().await;
    let s = status(&v.h).await;
    assert_eq!(s.state, "missing");
    assert_eq!(s.model, "small");
    assert!(
        s.dir.starts_with(&cache(&v.h).display().to_string()),
        "{}",
        s.dir
    );
    let (code, err, msg) = err_code(stt(&v.h, "", "audio/wav", tone_wav(1.0, 16_000)).await).await;
    assert_eq!((code, err.as_str()), (409, "stt_model_missing"), "{msg}");
    assert!(v.stt.seen.lock().unwrap().is_empty());
}

/// Scenario: Model download with progress and a checksum.
#[tokio::test]
async fn model_download_with_progress_and_checksum() {
    let v = start().await;
    let s = download(&v.h).await;
    assert_eq!(s.state, "downloading");
    assert_eq!(s.total, MODEL_BYTES as u64);
    // a second request while downloading does not start another download
    assert_eq!(download(&v.h).await.state, "downloading");
    let (s, progress) = wait_download(&v.h).await;
    assert_eq!(s.state, "ready", "{s:?}");
    assert_eq!(s.downloaded, MODEL_BYTES as u64);
    assert!(
        progress.iter().any(|p| *p > 0 && *p < MODEL_BYTES as u64),
        "no intermediate progress: {progress:?}"
    );
    let dir = cache(&v.h).join("stt");
    let files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(files, vec!["ggml-small.bin".to_string()]);
    assert!(s.models.iter().any(|m| m.id == "small" && m.ready));
}

/// Scenario: A corrupted download is discarded.
#[tokio::test]
async fn corrupted_download_is_discarded() {
    let v = start_with("", Some(&"0".repeat(64)), None).await;
    download(&v.h).await;
    let (s, _) = wait_download(&v.h).await;
    assert_eq!(s.state, "failed");
    assert!(s.error.unwrap().contains("SHA-256"));
    let dir = cache(&v.h).join("stt");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "partial file left"
    );
    let (code, err, _) = err_code(stt(&v.h, "", "audio/wav", tone_wav(1.0, 16_000)).await).await;
    assert_eq!((code, err.as_str()), (409, "stt_model_missing"));
}

/// Scenario: Recognize an uploaded recording; routed as class stt.
#[tokio::test]
async fn recognize_an_uploaded_recording() {
    let v = start().await;
    ready(&v).await;
    let r = stt(&v.h, "?language=auto", "audio/wav", tone_wav(2.0, 48_000)).await;
    assert_eq!(r.status(), 200);
    let res: SttResult = r.json().await.unwrap();
    assert_eq!(res.text, "Позвонить Ивану послезавтра в десять утра");
    assert_eq!(res.language, "ru");
    assert_eq!(res.engine, "local/whisper");
    assert_eq!(res.model, "small");
    assert_eq!(res.duration_ms, 2000);
    assert_eq!(res.route.class.as_deref(), Some("stt"));
    let seen = v.stt.seen.lock().unwrap().last().cloned().unwrap();
    assert_eq!(seen.samples, 32_000, "resampled to 16 kHz");
    assert_eq!(seen.language, Language::Auto);
    assert!(seen.model.starts_with(cache(&v.h)));
    // an explicit language is passed through; an unknown one is refused
    let r = stt(&v.h, "?language=en", "audio/wav", tone_wav(1.0, 16_000)).await;
    let res: SttResult = r.json().await.unwrap();
    assert_eq!(res.language, "en");
    let (code, _, _) =
        err_code(stt(&v.h, "?language=de", "audio/wav", tone_wav(1.0, 16_000)).await).await;
    assert_eq!(code, 400);
    // the decision is listed with the model decisions
    let view: RoutingView =
        v.h.get("/v1/routing")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert!(view.recent.iter().any(|d| d.task == "stt"));
    assert_eq!(
        view.task_classes.get("stt").map(String::as_str),
        Some("stt")
    );
}

/// Scenario: WebM, Ogg and MP4 recordings are accepted.
#[tokio::test]
async fn webm_ogg_and_mp4_recordings_are_accepted() {
    let v = start().await;
    ready(&v).await;
    let fx = |n: &str| {
        std::fs::read(format!(
            "{}/../lh-voice/tests/fixtures/{n}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    };
    for (f, mime) in [
        ("privet.webm", "audio/webm;codecs=opus"),
        ("privet.ogg", "audio/ogg"),
        ("privet.m4a", "audio/mp4"),
        ("privet.ogg", "application/octet-stream"),
    ] {
        let r = stt(&v.h, "", mime, fx(f)).await;
        assert_eq!(r.status(), 200, "{f} {mime}: {}", r.text().await.unwrap());
    }
}

/// Scenario: Unreadable or too long recordings are refused.
#[tokio::test]
async fn unreadable_or_too_long_recordings_are_refused() {
    let v = start_with("voice_input:\n  max_seconds: 5\n", None, None).await;
    ready(&v).await;
    let (code, err, _) =
        err_code(stt(&v.h, "", "audio/webm", b"not audio at all".to_vec()).await).await;
    assert_eq!((code, err.as_str()), (422, "bad_audio"));
    let (code, err, _) = err_code(stt(&v.h, "", "audio/wav", vec![]).await).await;
    assert_eq!((code, err.as_str()), (422, "bad_audio"));
    let (code, err, msg) = err_code(stt(&v.h, "", "audio/wav", tone_wav(6.0, 16_000)).await).await;
    assert_eq!((code, err.as_str()), (413, "bad_audio"), "{msg}");
    assert!(v.stt.seen.lock().unwrap().is_empty());
}

/// Every file under `dir` with its size.
fn files(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((p.clone(), e.metadata().map(|m| m.len()).unwrap_or(0)));
            }
        }
    }
    out
}

/// Scenario: Audio is not kept.
#[tokio::test]
async fn audio_is_not_kept() {
    let v = start().await;
    ready(&v).await;
    let marker: Vec<u8> = tone_wav(1.5, 22_050);
    let before = files(v.h.home.path());
    let r = stt(&v.h, "", "audio/wav", marker.clone()).await;
    assert_eq!(r.status(), 200);
    // a failing upload leaves nothing either
    let mut broken = marker.clone();
    broken.truncate(30);
    let _ = stt(&v.h, "", "audio/wav", broken).await;
    let after = files(v.h.home.path());
    let needle = &marker[200..264];
    for (p, _) in &after {
        if p.starts_with(cache(&v.h).join("stt")) {
            continue; // the model file
        }
        let bytes = std::fs::read(p).unwrap_or_default();
        assert!(
            !bytes.windows(needle.len()).any(|w| w == needle),
            "{} holds the recording",
            p.display()
        );
    }
    let new: Vec<_> = after
        .iter()
        .filter(|(p, _)| !before.iter().any(|(q, _)| q == p))
        .filter(|(p, _)| {
            let n = p.to_string_lossy();
            !(n.ends_with("-wal") || n.ends_with("-shm") || n.ends_with(".log"))
        })
        .collect();
    assert!(
        new.iter().all(|(p, _)| p
            .extension()
            .is_none_or(|e| e != "wav" && e != "webm" && e != "ogg")),
        "{new:?}"
    );
}

/// Scenario: Dictated dates go through the normal capture path.
#[tokio::test]
async fn dictated_dates_go_through_the_normal_capture_path() {
    let v = start().await;
    ready(&v).await;
    let res: SttResult = stt(&v.h, "", "audio/wav", tone_wav(1.0, 16_000))
        .await
        .json()
        .await
        .unwrap();
    // the client puts the text into the field; the user sends it as a capture
    let r =
        v.h.post("/v1/inbox")
            .json(&json!({"text": res.text, "source": {"channel": "app", "ref": "voice"}}))
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 201);
    let it: InboxItem = r.json().await.unwrap();
    let due = it.suggested_due.expect("a date was found");
    assert_eq!(
        due.value.as_deref().map(|d| &d[..10]),
        Some("2026-12-03"),
        "{due:?}"
    );
    assert_eq!(it.source.reference.as_deref(), Some("voice"));
}

/// Scenario: Names of people and projects help recognition.
#[tokio::test]
async fn names_of_people_and_projects_help_recognition() {
    let v = start().await;
    ready(&v).await;
    let r =
        v.h.post("/v1/people")
            .json(&json!({"name": "Елена Кузнецова"}))
            .send()
            .await
            .unwrap();
    assert!(r.status().is_success(), "{}", r.text().await.unwrap());
    let r =
        v.h.post("/v1/workspaces")
            .json(&json!({"name": "Ремонт дачи", "template": "general"}))
            .send()
            .await
            .unwrap();
    assert!(r.status().is_success(), "{}", r.text().await.unwrap());
    let _ = stt(&v.h, "", "audio/wav", tone_wav(1.0, 16_000)).await;
    let p = v.stt.seen.lock().unwrap().last().unwrap().prompt.clone();
    assert!(p.contains("OpenSpec"), "{p}");
    assert!(p.contains("Елена Кузнецова"), "{p}");
    assert!(p.contains("Ремонт дачи"), "{p}");
}

/// Scenario: A local-only project never sends voice to the cloud.
#[tokio::test]
async fn local_only_project_never_sends_voice_to_the_cloud() {
    let v = start_with("", None, Some("classes:\n  stt: [openai/whisper-1]\n")).await;
    ready(&v).await;
    let r =
        v.h.post("/v1/workspaces")
            .json(&json!({"name": "Личное", "template": "general"}))
            .send()
            .await
            .unwrap();
    let w: lh_proto::workspaces::CreatedWorkspace = r.json().await.unwrap();
    let manifest = PathBuf::from(&w.workspace.path).join(".lh/project.yaml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        text.replace("privacy: normal", "privacy: local-only"),
    )
    .unwrap();
    let (code, err, msg) = err_code(
        stt(
            &v.h,
            &format!("?workspace={}", w.workspace.id),
            "audio/wav",
            tone_wav(1.0, 16_000),
        )
        .await,
    )
    .await;
    assert_eq!((code, err.as_str()), (409, "stt_unavailable"));
    assert!(msg.contains("local-only"), "{msg}");
    assert!(v.stt.seen.lock().unwrap().is_empty());
    // with the local engine in the chain the project's recording stays local
    std::fs::write(
        v.h.config().join("policy.yaml"),
        "classes:\n  stt: [openai/whisper-1, local/whisper]\n",
    )
    .unwrap();
    let r = stt(
        &v.h,
        &format!("?workspace={}", w.workspace.id),
        "audio/wav",
        tone_wav(1.0, 16_000),
    )
    .await;
    let res: SttResult = r.json().await.unwrap();
    assert_eq!(res.engine, "local/whisper");
    assert!(res.route.steps.iter().any(|s| s.rule == "privacy"));
}

/// Scenario: The model is unloaded when idle.
#[tokio::test]
async fn the_model_is_unloaded_when_idle() {
    let v = start_with("voice_input:\n  unload_after_seconds: 1\n", None, None).await;
    ready(&v).await;
    let r = stt(&v.h, "", "audio/wav", tone_wav(1.0, 16_000)).await;
    assert_eq!(r.status(), 200);
    assert!(status(&v.h).await.loaded);
    for _ in 0..50 {
        if !status(&v.h).await.loaded {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the model stayed loaded");
}
