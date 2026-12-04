//! Natural voices (change simplify-voice-ux): a Piper voice is downloaded with progress and a
//! SHA-256 check, becomes the default voice, and readings go through the downloaded engine.
//! The "engine" here is a shell script in a fake archive that copies a WAV and logs its
//! arguments; no real model and no sound.
#![cfg(unix)]

use crate::common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::routing::get;
use common::Harness;
use lh_proto::speech::{SpeechState, SpeechStatus, VoiceList};
use lhd::speech::FakeEngine;
use lhd::speech::piper::{Archive, Catalog, VoiceSpec};
use serde_json::json;

const SCRIPT: &str = r#"#!/bin/sh
dir="$(cd "$(dirname "$0")/.." && pwd)"
out=""
for a in "$@"; do
  case "$a" in --output-filename=*) out="${a#--output-filename=}" ;; esac
done
for a in "$@"; do printf '%s\n' "$a"; done >> "$dir/calls.log"
echo "--" >> "$dir/calls.log"
cp "$dir/lib/libonnxruntime.fake" "$out"
"#;

fn wav() -> Vec<u8> {
    let samples: Vec<f32> = (0..4410)
        .map(|i| (i as f32 / 22050.0 * 440.0 * std::f32::consts::TAU).sin() * 0.2)
        .collect();
    lh_voice::audio::wav_bytes(&samples, 22050, 1)
}

/// A `tar.bz2` with these `(path, bytes, mode)` entries.
fn tbz(entries: &[(&str, Vec<u8>, u32)]) -> Vec<u8> {
    let mut b = tar::Builder::new(bzip2::write::BzEncoder::new(
        Vec::new(),
        bzip2::Compression::fast(),
    ));
    for (path, data, mode) in entries {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(*mode);
        // written by hand: the builder refuses `..`, a hostile archive need not
        let name = path.as_bytes();
        h.as_old_mut().name[..name.len()].copy_from_slice(name);
        h.set_cksum();
        b.append(&h, data.as_slice()).unwrap();
    }
    b.into_inner().unwrap().finish().unwrap()
}

fn sha(b: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, b)
        .as_ref()
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

struct Files {
    runtime: Vec<u8>,
    espeak: Vec<u8>,
    voice: Vec<u8>,
}

fn files() -> Files {
    let rt = "sherpa-onnx-v1.13.8-test";
    Files {
        runtime: tbz(&[
            (
                &format!("{rt}/bin/sherpa-onnx-offline-tts"),
                SCRIPT.as_bytes().to_vec(),
                0o755,
            ),
            (&format!("{rt}/lib/libonnxruntime.fake"), wav(), 0o644),
            (
                &format!("{rt}/bin/sherpa-onnx"),
                b"other tool".to_vec(),
                0o755,
            ),
            ("../escape.txt", b"no".to_vec(), 0o644),
        ]),
        espeak: tbz(&[("espeak-ng-data/phontab", b"phonemes".to_vec(), 0o644)]),
        voice: tbz(&[
            (
                "vits-piper-ru_RU-irina-medium/ru_RU-irina-medium.onnx",
                vec![7; 50_000],
                0o644,
            ),
            (
                "vits-piper-ru_RU-irina-medium/tokens.txt",
                b"_ 0\n".to_vec(),
                0o644,
            ),
            (
                "vits-piper-ru_RU-irina-medium/espeak-ng-data/phontab",
                b"dup".to_vec(),
                0o644,
            ),
        ]),
    }
}

async fn server(f: &Files) -> String {
    let (r, e, v) = (f.runtime.clone(), f.espeak.clone(), f.voice.clone());
    let slow = |b: Vec<u8>| {
        let chunks: Vec<Result<Vec<u8>, std::io::Error>> =
            b.chunks(4_000).map(|c| Ok(c.to_vec())).collect();
        axum::body::Body::from_stream(futures::StreamExt::then(
            futures::stream::iter(chunks),
            |c| async move {
                tokio::time::sleep(Duration::from_millis(5)).await;
                c
            },
        ))
    };
    let app = axum::Router::new()
        .route("/rt.tar.bz2", get(move || async move { slow(r) }))
        .route("/espeak.tar.bz2", get(move || async move { slow(e) }))
        .route("/irina.tar.bz2", get(move || async move { slow(v) }));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    format!("http://{addr}")
}

fn catalog(url: &str, f: &Files, voice_sha: Option<&str>) -> Catalog {
    let a = |path: &str, b: &[u8]| Archive {
        path: path.into(),
        bytes: b.len() as u64,
        sha256: sha(b),
    };
    let mut voice = a("irina.tar.bz2", &f.voice);
    if let Some(s) = voice_sha {
        voice.sha256 = s.into();
    }
    Catalog {
        base_url: url.into(),
        runtime: Some(a("rt.tar.bz2", &f.runtime)),
        espeak: a("espeak.tar.bz2", &f.espeak),
        voices: vec![VoiceSpec {
            id: "ru_RU-irina-medium".into(),
            name: "Ирина".into(),
            lang: "ru".into(),
            gender: "female".into(),
            archive: voice,
        }],
    }
}

async fn start(voice_sha: Option<&str>) -> (Harness, Arc<FakeEngine>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("config")).unwrap();
    std::fs::write(
        dir.path().join("config/settings.yaml"),
        "memory:\n  engine: sqlite\n  extract: false\ndefault_model: fake/m\n",
    )
    .unwrap();
    let f = files();
    let url = server(&f).await;
    let cat = catalog(&url, &f, voice_sha);
    let engine = Arc::new(FakeEngine::new());
    let e = engine.clone();
    let (model, calls) = common::fake_model();
    let h = common::start_opts(dir, common::test_tools, model, calls, move |mut o| {
        o.piper_catalog = Some(cat);
        o.with_speech(e)
    })
    .await;
    (h, engine)
}

async fn voices(h: &Harness) -> VoiceList {
    h.get("/v1/speech/voices")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn wait_voice(h: &Harness, state: &str) -> VoiceList {
    for _ in 0..500 {
        let v = voices(h).await;
        if v.catalog[0].state == state {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("voice never became {state}: {:?}", voices(h).await.catalog);
}

fn piper_dir(h: &Harness) -> std::path::PathBuf {
    h.home.path().join("cache/tts/piper")
}

fn list(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    for e in walk(dir) {
        out.push(e.strip_prefix(dir).unwrap().display().to_string());
    }
    out.sort();
    out
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// simplify-voice-ux "Download a natural voice" and "A downloaded natural voice reads by
/// default".
#[tokio::test]
async fn download_a_natural_voice_and_read_with_it() {
    let (h, fake) = start(None).await;
    let v = voices(&h).await;
    assert_eq!(v.catalog.len(), 1);
    let c = &v.catalog[0];
    assert_eq!(
        (c.id.as_str(), c.state.as_str(), c.lang.as_str()),
        ("piper:ru_RU-irina-medium", "missing", "ru")
    );
    assert!(v.engine_bytes > 0);
    // before the download the system voice reads (Enhanced before compact)
    assert_eq!(v.default_voice.as_deref(), Some("Yuri (Enhanced)"));

    let r = h
        .post("/v1/speech/voices/download")
        .json(&json!({"voice": "ru_RU-irina-medium"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 202);
    // a second request joins the running download
    let r = h
        .post("/v1/speech/voices/download")
        .json(&json!({"voice": "piper:ru_RU-irina-medium"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 202);
    let v = wait_voice(&h, "ready").await;
    assert_eq!(v.engine_bytes, 0);
    assert_eq!(v.voices[0].id, "piper:ru_RU-irina-medium");
    assert_eq!(v.voices[0].engine, "piper");
    assert_eq!(v.voices[0].name, "Ирина (Piper)");
    assert_eq!(v.default_voice.as_deref(), Some("piper:ru_RU-irina-medium"));
    assert_eq!(
        list(&piper_dir(&h)),
        [
            "espeak-ng-data/.sha256",
            "espeak-ng-data/phontab",
            "runtime/.sha256",
            "runtime/bin/sherpa-onnx-offline-tts",
            "runtime/lib/libonnxruntime.fake",
            "voices/ru_RU-irina-medium/.sha256",
            "voices/ru_RU-irina-medium/model.onnx",
            "voices/ru_RU-irina-medium/tokens.txt",
        ],
        "only the needed files, nothing outside, no partial downloads"
    );
    assert!(!h.home.path().join("cache/tts/escape.txt").exists());

    // the settings name no voice: Russian goes to Piper, English to the system voice
    let r = h
        .post("/v1/speech/speak")
        .json(&json!({"text": "Привет! Встреча завтра в 15:00.\n\nThe end.", "rate": 90}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 202);
    for _ in 0..300 {
        let s: SpeechStatus = h
            .get("/v1/speech")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if s.state == SpeechState::Idle {
            assert!(s.error.is_none(), "{s:?}");
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let calls = std::fs::read_to_string(piper_dir(&h).join("runtime/calls.log")).unwrap();
    let dir = piper_dir(&h);
    assert!(calls.contains(&format!(
        "--vits-model={}",
        dir.join("voices/ru_RU-irina-medium/model.onnx").display()
    )));
    assert!(calls.contains(&format!(
        "--vits-data-dir={}",
        dir.join("espeak-ng-data").display()
    )));
    assert!(calls.contains("--vits-length-scale=2.00"));
    assert!(
        calls.contains("Встреча завтра в 15 ноль-ноль.\n--"),
        "{calls}"
    );
    let system: Vec<String> = fake.texts();
    assert_eq!(
        system,
        ["The end."],
        "only English went to the system voice"
    );
    // the fake player got the files rendered by the helper, and they are gone
    let played = fake.files.lock().unwrap().clone();
    assert_eq!(played.len(), 2);
    assert!(played.iter().all(|p| !p.exists()));

    // a voice picked in the settings wins; the sample button names a voice per reading
    let r = h
        .post("/v1/speech/speak")
        .json(&json!({"text": "Проверка голоса.", "voice": "Milena"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 202);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fake.texts().last().unwrap(), "Проверка голоса.");
}

/// simplify-voice-ux "A corrupted voice download is discarded".
#[tokio::test]
async fn corrupted_voice_download_is_discarded() {
    let (h, _) = start(Some(&"0".repeat(64))).await;
    let r = h
        .post("/v1/speech/voices/download")
        .json(&json!({"voice": "ru_RU-irina-medium"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 202);
    let v = wait_voice(&h, "failed").await;
    assert!(
        v.catalog[0].error.as_deref().unwrap().contains("SHA-256"),
        "{:?}",
        v.catalog[0]
    );
    assert!(!piper_dir(&h).join("voices").exists());
    assert!(
        list(&piper_dir(&h)).iter().all(|f| !f.ends_with(".part")),
        "no partial file"
    );
    assert_eq!(v.default_voice.as_deref(), Some("Yuri (Enhanced)"));
    let r = h
        .post("/v1/speech/voices/download")
        .json(&json!({"voice": "ru_RU-nobody-medium"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 400);
}
