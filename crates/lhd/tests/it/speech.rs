//! Reading aloud over HTTP and from the agent (change add-tts), with a fake engine that never
//! makes a sound.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use common::{Harness, is_end};
use lh_proto::speech::{SpeechState, SpeechStatus, VoiceList};
use lhd::speech::FakeEngine;
use serde_json::json;

const M: &str = "fake/m";

async fn start(engine: Arc<FakeEngine>) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("config")).unwrap();
    std::fs::write(
        dir.path().join("config/settings.yaml"),
        "memory:\n  engine: sqlite\n  extract: false\ndefault_model: fake/m\nspeech:\n  voice_en: Daniel\n  rate: 200\n",
    )
    .unwrap();
    let (model, calls) = common::fake_model();
    common::start_opts(dir, common::test_tools, model, calls, move |o| {
        o.with_speech(engine)
    })
    .await
}

async fn status(h: &Harness) -> SpeechStatus {
    h.get("/v1/speech")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn wait_state(h: &Harness, want: SpeechState) -> SpeechStatus {
    for _ in 0..300 {
        let s = status(h).await;
        if s.state == want {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("speech never reached {want:?}: {:?}", status(h).await);
}

/// add-tts "Speak through the API": paragraphs, voices per language, progress, feature listed.
#[tokio::test]
async fn speak_through_the_api() {
    let e = Arc::new(FakeEngine::new());
    let h = start(e.clone()).await;
    let health: lh_proto::Health = h
        .get("/v1/health")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(health.features.iter().any(|f| f == "speech"));
    let r = h
        .post("/v1/speech/speak")
        .json(&json!({"text": "# Итоги\n\nВстреча в 15:00, см. https://example.com.\n\n```\nrm -rf /\n```\n\nThe end.", "source": "msg-7"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 202);
    let st: SpeechStatus = r.json().await.unwrap();
    assert_eq!((st.paragraphs, st.source.as_deref()), (3, Some("msg-7")));
    let done = wait_state(&h, SpeechState::Idle).await;
    assert_eq!(done.progress, 1.0);
    let spoken = e.spoken.lock().unwrap().clone();
    assert_eq!(
        spoken,
        [
            (
                "Итоги.".to_string(),
                Some("Yuri (Enhanced)".to_string()),
                200
            ),
            (
                "Встреча в 15 ноль-ноль, смотри ссылка.".to_string(),
                Some("Yuri (Enhanced)".to_string()),
                200
            ),
            ("The end.".to_string(), Some("Daniel".to_string()), 200),
        ]
    );
    let v: VoiceList = h
        .get("/v1/speech/voices")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(v.engine.as_deref(), Some("fake"));
    assert_eq!(v.voices.len(), 3);
    let r = h
        .post("/v1/speech/speak")
        .json(&json!({"text": "```\nx\n```"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 400);
    let err: lh_proto::ApiError = r.json().await.unwrap();
    assert_eq!(err.error.code, "nothing_to_say");
}

/// add-tts "No voice on Linux": the API answers 503 `no_voice` with the message.
#[tokio::test]
async fn no_voice_answers_503() {
    let e = Arc::new(FakeEngine {
        unavailable: Some("нет голоса: установите espeak-ng".into()),
        ..FakeEngine::new()
    });
    let h = start(e).await;
    let r = h
        .post("/v1/speech/speak")
        .json(&json!({"text": "Привет"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 503);
    let err: lh_proto::ApiError = r.json().await.unwrap();
    assert_eq!(err.error.code, "no_voice");
    assert!(err.error.message.starts_with("нет голоса"));
    let v: VoiceList = h
        .get("/v1/speech/voices")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(v.engine.is_none() && v.unavailable.is_some());
}

/// add-tts "Pause, resume and stop" over HTTP, and "A new message stops reading".
#[tokio::test]
async fn a_new_message_stops_reading() {
    let e = Arc::new(FakeEngine::new().holding());
    let h = start(e.clone()).await;
    h.post("/v1/speech/speak")
        .json(&json!({"text": "Длинный ответ.\n\nВторой абзац."}))
        .send()
        .await
        .unwrap();
    wait_state(&h, SpeechState::Playing).await;
    let p: SpeechStatus = h
        .post("/v1/speech/pause")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(p.state, SpeechState::Paused);
    let p: SpeechStatus = h
        .post("/v1/speech/resume")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(p.state, SpeechState::Playing);
    let t = h.create().await;
    h.say(&t.id, "спасибо, дальше не надо", Some(M)).await;
    assert_eq!(status(&h).await.state, SpeechState::Idle);
    h.calls.next().await.answer(&["хорошо"]);
    h.wait_until(&t.id, is_end).await;
    // stop when idle is a no-op
    let p: SpeechStatus = h
        .post("/v1/speech/stop")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(p.state, SpeechState::Idle);
    e.hold.store(false, Ordering::SeqCst);
}

/// add-tts "The agent reads aloud on request": `speak` runs without approval when asked, and
/// refuses when the user did not ask to hear anything.
#[tokio::test]
async fn the_agent_reads_aloud_on_request() {
    let e = Arc::new(FakeEngine::new());
    let h = start(e.clone()).await;
    let t = h.create().await;
    h.say(&t.id, "Прочитай вслух план на завтра", Some(M)).await;
    let c = h.calls.next().await;
    let tool = c
        .req
        .tools
        .iter()
        .find(|t| t.name == "speak")
        .expect("speak offered");
    assert!(tool.description.contains("прочитай вслух"));
    c.call_tools(&[(
        "s1",
        "speak",
        json!({"text": "Утром спорт, в 10:00 созвон."}),
    )]);
    let c = h.calls.next().await;
    let (r, err) = c.result("s1");
    assert!(!err && r.contains("Reading aloud now: 1 paragraph"), "{r}");
    c.answer(&["Читаю вслух."]);
    h.wait_until(&t.id, is_end).await;
    let evs = h.events(&t.id).await;
    assert!(
        !common::types(&evs).contains(&"approval_requested"),
        "{:?}",
        common::types(&evs)
    );
    wait_state(&h, SpeechState::Idle).await;
    assert_eq!(e.texts(), ["Утром спорт, в 10 ноль-ноль созвон."]);

    h.say(&t.id, "Какой план на завтра?", Some(M)).await;
    let c = h.calls.next().await;
    c.call_tools(&[("s2", "speak", json!({"text": "План."}))]);
    let c = h.calls.next().await;
    let (r, err) = c.result("s2");
    assert!(
        err && r.contains("only when the user explicitly asks"),
        "{r}"
    );
    c.answer(&["План: …"]);
    h.wait_until(&t.id, is_end).await;
    assert_eq!(e.texts().len(), 1);
}

/// settings "Speech settings validated".
#[tokio::test]
async fn speech_settings_validated() {
    let e = Arc::new(FakeEngine::new());
    let h = start(e.clone()).await;
    let patch = |body: serde_json::Value| {
        h.http
            .patch(h.url("/v1/settings"))
            .bearer_auth(&h.token)
            .json(&body)
            .send()
    };
    let r = patch(json!({"speech": {"rate": 220}})).await.unwrap();
    assert!(r.status().is_success(), "{}", r.text().await.unwrap());
    h.post("/v1/speech/speak")
        .json(&json!({"text": "Раз."}))
        .send()
        .await
        .unwrap();
    wait_state(&h, SpeechState::Idle).await;
    assert_eq!(e.spoken.lock().unwrap()[0].2, 220);
    let r = patch(json!({"speech": {"rate": 500}})).await.unwrap();
    assert_eq!(r.status().as_u16(), 400);
    assert!(r.text().await.unwrap().contains("speech.rate"));
}
