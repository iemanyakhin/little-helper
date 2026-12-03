//! Voice in Telegram (spec: telegram-voice; change add-telegram-voice) against the mock Bot
//! API, a fake recognizer and the fake reading engine: a voice note becomes a capture marked
//! «(голос)» or a question to the assistant, only from the owner's chat, and its audio is not
//! kept; «Ответить голосом» under answers and the brief sends an Ogg/Opus voice note.

use crate::common;
use crate::tg_mock::{Mock, TOKEN};

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Harness, WAIT};
use lh_platform::secrets::{MemoryStore, SecretStore};
use lh_proto::telegram::TelegramPairing;
use lh_proto::{InboxItem, InboxList};
use lh_voice::models::ModelSpec;
use lh_voice::{Pcm, Request, Transcriber, Transcript, VoiceError};
use lhd::speech::FakeEngine;
use serde_json::Value;

const OWNER: i64 = 1001;
const STRANGER: i64 = 2002;
const SETTINGS: &str = "memory:\n  engine: sqlite\n  extract: false\ntime:\n  tz: Europe/Moscow\ntelegram:\n  enabled: true\nmodules:\n  productivity:\n    enabled: true\ndefault_model: fake/m\nnudges:\n  quiet_hours:\n    from: \"21:00\"\n    to: \"09:00\"\n";
/// The fake model file: only its size is checked.
const MODEL_BYTES: u64 = 64;

/// A recognizer that answers a set text and counts the samples it heard.
#[derive(Default)]
struct FakeStt {
    reply: Mutex<String>,
    heard: Mutex<Vec<usize>>,
}

impl Transcriber for FakeStt {
    fn transcribe(&self, _model: &Path, req: &Request) -> Result<Transcript, VoiceError> {
        self.heard.lock().unwrap().push(req.pcm.samples.len());
        Ok(Transcript {
            text: self.reply.lock().unwrap().clone(),
            language: "ru".into(),
        })
    }
    fn loaded(&self) -> bool {
        false
    }
    fn unload(&self) {}
}

fn catalog() -> Vec<ModelSpec> {
    vec![ModelSpec {
        id: "small",
        file: "ggml-small.bin",
        bytes: MODEL_BYTES,
        sha256: "00",
    }]
}

struct Env {
    h: Harness,
    mock: Mock,
    stt: Arc<FakeStt>,
    speech: Arc<FakeEngine>,
}

/// `local_time`: the daemon's clock, Moscow time `HH:MM` on 2026-12-01.
async fn start_with(engine: FakeEngine, model_ready: bool, local_time: &str) -> Env {
    let mock = Mock::start("lh_test_bot").await;
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let config = home.path().join("config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("settings.yaml"), SETTINGS).unwrap();
    if model_ready {
        let stt_dir = home.path().join("cache/stt");
        std::fs::create_dir_all(&stt_dir).unwrap();
        std::fs::write(
            stt_dir.join("ggml-small.bin"),
            vec![7u8; MODEL_BYTES as usize],
        )
        .unwrap();
    }
    let secrets = MemoryStore::new();
    secrets.set(lhd::telegram::ACCOUNT, TOKEN).unwrap();
    let cfg = lhd::telegram::Config {
        api_base: mock.url.clone(),
        secrets: Arc::new(secrets),
        poll_timeout_s: 1,
        backoff_min: Duration::from_millis(100),
        backoff_max: Duration::from_millis(800),
        idle_recheck: Duration::from_millis(50),
    };
    let stt = Arc::new(FakeStt::default());
    let speech = Arc::new(engine);
    let (model, calls) = common::fake_model();
    let (s, e) = (stt.clone(), speech.clone());
    let us = format!("2026-12-01T{local_time}:00+03:00")
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_microsecond();
    let h = common::start_opts(home, common::test_tools, model, calls, move |mut o| {
        o.clock = Arc::new(move || us);
        o.stt_catalog = Some(catalog());
        o.with_telegram()
            .with_telegram_config(cfg)
            .with_speech(e)
            .with_stt(s, None)
    })
    .await;
    let r = h.post("/v1/telegram/pair").send().await.unwrap();
    assert_eq!(r.status(), 201);
    let p: TelegramPairing = r.json().await.unwrap();
    mock.push_text(OWNER, &format!("/start {}", p.code));
    assert!(!mock.wait_sent(OWNER, 1, WAIT).await.is_empty());
    Env {
        h,
        mock,
        stt,
        speech,
    }
}

async fn start() -> Env {
    start_with(FakeEngine::new(), true, "12:00").await
}

/// 1.2 s of a tone as a Telegram-like Ogg/Opus voice note.
fn voice_note() -> Vec<u8> {
    let n = lh_voice::SAMPLE_RATE as usize * 6 / 5;
    let pcm = Pcm {
        samples: (0..n)
            .map(|i| (i as f32 / 16_000.0 * 250.0 * std::f32::consts::TAU).sin() * 0.3)
            .collect(),
    };
    lh_voice::ogg_opus::encode(&pcm).unwrap()
}

fn text(v: &Value) -> String {
    v["text"].as_str().unwrap_or("").to_string()
}

async fn inbox(h: &Harness) -> Vec<InboxItem> {
    h.get("/v1/inbox?status=all")
        .send()
        .await
        .unwrap()
        .json::<InboxList>()
        .await
        .unwrap()
        .items
}

/// Wait for a message to the owner that satisfies `pred`.
async fn wait_message(mock: &Mock, pred: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + WAIT;
    loop {
        if let Some(m) = mock.sent_to(OWNER).into_iter().find(|m| pred(m)) {
            return m;
        }
        assert!(
            Instant::now() < end,
            "no such message in {:#?}",
            mock.sent_to(OWNER)
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Wait for a call of `method` that satisfies `pred`; its body.
async fn wait_call(mock: &Mock, method: &str, pred: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + WAIT;
    loop {
        if let Some(r) = mock.calls(method).into_iter().find(|r| pred(&r.body)) {
            return r.body;
        }
        assert!(Instant::now() < end, "no {method} call");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The `vo:<n>` data of a voice button in a keyboard, if any.
fn voice_data(markup: &Value) -> Option<String> {
    markup["inline_keyboard"]
        .as_array()?
        .iter()
        .flat_map(|row| row.as_array().cloned().unwrap_or_default())
        .filter_map(|b| b["callback_data"].as_str().map(str::to_string))
        .find(|d| d.starts_with("vo:"))
}

async fn wait_voice(mock: &Mock, n: usize) -> crate::tg_mock::VoiceUpload {
    let end = Instant::now() + WAIT;
    loop {
        if let Some(v) = mock.state.voices.lock().unwrap().get(n - 1).cloned() {
            return v;
        }
        assert!(Instant::now() < end, "no voice message sent");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// telegram-voice "Voice message becomes a capture" and "Audio is not kept".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn voice_message_becomes_a_capture() {
    let env = start().await;
    *env.stt.reply.lock().unwrap() = "Купить молоко завтра".into();
    let note = voice_note();
    let before = env.mock.sent_to(OWNER).len();
    env.mock.push_voice(OWNER, note.clone(), 2);
    let m = wait_message(&env.mock, |m| text(m).contains("молоко")).await;
    let t = text(&m);
    assert!(t.starts_with("Во «Входящих»: Купить молоко завтра"), "{t}");
    assert!(
        t.contains("(срок: "),
        "dates go through the temporal engine: {t}"
    );
    assert!(t.ends_with(" (голос)"), "{t}");
    assert_eq!(env.mock.sent_to(OWNER).len(), before + 1, "one reply");
    // the recognizer heard the decoded note (~1.2 s at 16 kHz)
    let heard = env.stt.heard.lock().unwrap().clone();
    assert_eq!(heard.len(), 1);
    assert!((18_000..=20_500).contains(&heard[0]), "{heard:?}");
    let items = inbox(&env.h).await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].text, "Купить молоко завтра");
    assert_eq!(items[0].source.channel, "telegram");
    assert!(
        items[0]
            .source
            .reference
            .as_deref()
            .is_some_and(|r| r.starts_with("voice:")),
        "{:?}",
        items[0].source
    );
    assert_eq!(env.mock.state.downloads.lock().unwrap().len(), 1);
    // no copy of the recording anywhere in the daemon's home
    let needle = &note[note.len() / 2..note.len() / 2 + 48];
    for p in files(env.h.home.path()) {
        let bytes = std::fs::read(&p).unwrap_or_default();
        assert!(
            !bytes.windows(needle.len()).any(|w| w == needle),
            "{} holds the recording",
            p.display()
        );
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        assert!(
            !["ogg", "oga", "opus", "wav"].contains(&ext),
            "{}",
            p.display()
        );
    }
}

/// telegram-voice "A dictated question goes to the assistant" and "Reply by voice".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dictated_question_and_voice_reply() {
    let env = start().await;
    *env.stt.reply.lock().unwrap() = "Вопрос, что у меня завтра?".into();
    env.mock.push_voice(OWNER, voice_note(), 2);
    let c = env.h.calls.next().await;
    let asked = c
        .messages()
        .into_iter()
        .rev()
        .find(|(r, _)| r == "user")
        .map(|m| m.1)
        .unwrap();
    assert!(asked.contains("что у меня завтра?"), "{asked}");
    assert!(!asked.to_lowercase().contains("вопрос,"), "{asked}");
    c.answer(&["Завтра в 10:00 планёрка.\n\nПотом свободно."]);
    // the button goes under the answer's last message
    let markup = wait_call(&env.mock, "editMessageReplyMarkup", |b| {
        voice_data(&b["reply_markup"]).is_some()
    })
    .await;
    let data = voice_data(&markup["reply_markup"]).unwrap();
    let answer_id = markup["message_id"].as_i64().unwrap();
    assert!(inbox(&env.h).await.is_empty(), "a question is not captured");
    env.mock.push_callback(OWNER, OWNER, answer_id, &data);
    let v = wait_voice(&env.mock, 1).await;
    assert!(v.file.starts_with(b"OggS"), "an Ogg file");
    assert!(v.file.windows(8).any(|w| w == b"OpusHead"), "Opus inside");
    assert_eq!(v.file_type, "audio/ogg");
    assert_eq!(v.fields["chat_id"], OWNER.to_string());
    assert!(v.fields["reply_parameters"].contains(&answer_id.to_string()));
    assert!(
        !v.fields.contains_key("disable_notification"),
        "daytime: with a sound"
    );
    // the decoded voice note lasts as long as the two rendered paragraphs and a pause
    let pcm = lh_voice::audio::decode(&v.file, Some("audio/ogg"), 60_000).unwrap();
    assert!(
        (600..=800).contains(&pcm.duration_ms()),
        "{} ms",
        pcm.duration_ms()
    );
    let read = env.speech.texts();
    assert_eq!(read.len(), 2, "{read:?}");
    assert!(read[0].contains("планёрка"), "{read:?}");
    assert_eq!(
        env.h
            .get("/v1/speech")
            .send()
            .await
            .unwrap()
            .json::<lh_proto::speech::SpeechStatus>()
            .await
            .unwrap()
            .state,
        lh_proto::speech::SpeechState::Idle,
        "nothing played aloud on the computer"
    );
    assert!(
        env.speech.files.lock().unwrap().is_empty(),
        "nothing played"
    );
}

/// telegram-voice: chat mode sends dictated text to the assistant.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chat_mode_takes_voice() {
    let env = start().await;
    env.mock.push_text(OWNER, "/chat on");
    wait_message(&env.mock, |m| text(m).starts_with("Режим чата включён")).await;
    *env.stt.reply.lock().unwrap() = "Как дела у проекта".into();
    env.mock.push_voice(OWNER, voice_note(), 1);
    let c = env.h.calls.next().await;
    assert!(
        c.messages()
            .iter()
            .any(|(r, t)| r == "user" && t.contains("Как дела у проекта"))
    );
    c.answer(&["Всё по плану."]);
    wait_call(&env.mock, "editMessageReplyMarkup", |b| {
        voice_data(&b["reply_markup"]).is_some()
    })
    .await;
    assert!(inbox(&env.h).await.is_empty());
}

/// telegram-voice "Voice from a foreign chat is ignored".
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn foreign_voice_is_ignored() {
    let env = start().await;
    *env.stt.reply.lock().unwrap() = "чужое".into();
    env.mock.push_voice(STRANGER, voice_note(), 1);
    // a later owner message proves the foreign update was handled
    env.mock.push_text(OWNER, "своё дело");
    wait_message(&env.mock, |m| text(m).contains("своё дело")).await;
    assert!(env.mock.calls("getFile").is_empty(), "not downloaded");
    assert!(env.mock.state.downloads.lock().unwrap().is_empty());
    assert!(env.stt.heard.lock().unwrap().is_empty(), "not recognized");
    assert!(env.mock.sent_to(STRANGER).is_empty(), "no answer");
    let texts: Vec<String> = inbox(&env.h).await.into_iter().map(|i| i.text).collect();
    assert_eq!(texts, ["своё дело"]);
    // a voice button pressed from a foreign chat does nothing either
    env.mock.push_callback(STRANGER, STRANGER, 5, "vo:1");
    env.mock.push_text(OWNER, "ещё дело");
    wait_message(&env.mock, |m| text(m).contains("ещё дело")).await;
    assert!(env.mock.state.voices.lock().unwrap().is_empty());
}

/// telegram-voice: the morning brief offers a voice reply; quiet hours make it silent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn brief_by_voice_in_quiet_hours() {
    let env = start_with(FakeEngine::new(), true, "22:30").await;
    env.mock.push_text(OWNER, "/brief");
    // the model only phrases the brief; an empty answer keeps the plain text
    env.h.calls.next().await.answer(&[""]);
    let m = wait_message(&env.mock, |m| voice_data(&m["reply_markup"]).is_some()).await;
    let data = voice_data(&m["reply_markup"]).unwrap();
    env.mock.push_callback(OWNER, OWNER, 1234, &data);
    let v = wait_voice(&env.mock, 1).await;
    assert!(v.file.starts_with(b"OggS"));
    assert_eq!(
        v.fields.get("disable_notification").map(String::as_str),
        Some("true"),
        "inside the quiet hours the voice arrives silently"
    );
    // a button whose text is gone answers with a toast, no voice
    env.mock.push_callback(OWNER, OWNER, 1234, "vo:999");
    let toast = wait_call(&env.mock, "answerCallbackQuery", |b| {
        b["text"]
            .as_str()
            .is_some_and(|t| t.contains("уже не озвучить"))
    })
    .await;
    assert!(toast["text"].is_string());
    assert_eq!(env.mock.state.voices.lock().unwrap().len(), 1);
}

/// telegram-voice: without a voice there is no button; without the model, a hint.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_voice_no_button_and_model_hint() {
    let engine = FakeEngine {
        unavailable: Some("нет голоса: say не найден".into()),
        ..FakeEngine::new()
    };
    let env = start_with(engine, false, "12:00").await;
    let before = env.mock.sent_to(OWNER).len();
    env.mock.push_text(OWNER, "/brief");
    env.h.calls.next().await.answer(&[""]);
    let sent = env.mock.wait_sent(OWNER, before + 1, WAIT).await;
    assert!(sent.len() > before, "no brief");
    assert!(
        voice_data(&sent[before].body["reply_markup"]).is_none(),
        "no voice button without a voice"
    );
    env.mock.push_voice(OWNER, voice_note(), 1);
    let hint = wait_message(&env.mock, |m| text(m).contains("скачайте модель")).await;
    assert!(text(&hint).contains("Настройки → Голос"), "{}", text(&hint));
    assert!(env.stt.heard.lock().unwrap().is_empty());
    assert!(inbox(&env.h).await.is_empty());
}
