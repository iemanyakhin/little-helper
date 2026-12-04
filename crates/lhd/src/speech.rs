//! Reading aloud on request (change add-tts; ADR 0009 §4): one speaker per daemon, fed by the
//! desktop «Озвучить» button, `/say`, `lh say` and the `speak` tool.
//!
//! The text is prepared ([`text::prepare`]) and read paragraph by paragraph: each paragraph is
//! rendered by the engine's helper process into a WAV file in a private temporary folder and
//! played by another helper; the next paragraph renders while one plays. Every file is deleted
//! as soon as it was played, and the folder when the reading ends, so nothing stays on disk;
//! the text is never logged. A new reading, `stop`, or a new user message in any thread stops
//! the current one.

pub mod piper;
pub mod text;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use lh_platform::speech::{self as sys, SystemSpeech, Voice};
use lh_proto::speech::{SpeakRequest, SpeechState, SpeechStatus, VoiceInfo, VoiceList};
use tokio::io::AsyncWriteExt;

use crate::settings::Settings;
use text::{Lang, Paragraph};

/// Longest a helper may take to render one paragraph.
const RENDER_TIMEOUT: Duration = Duration::from_secs(60);
/// How often the player checks for pause, stop and the end of a paragraph.
const TICK: Duration = Duration::from_millis(40);

/// A paragraph being played by a helper process.
pub trait Playing: Send {
    fn pause(&mut self) -> Result<(), String>;
    fn resume(&mut self) -> Result<(), String>;
    /// Stop playing now (the file may be deleted right after).
    fn stop(&mut self);
    /// The paragraph has been played to the end (or the player died).
    fn finished(&mut self) -> bool;
}

/// What speaks: the system voices ([`SystemEngine`]) or a fake in tests ([`FakeEngine`]).
pub trait Engine: Send + Sync {
    /// The engine's name, or why nothing can speak («нет голоса: …»).
    fn check(&self) -> Result<String, String>;
    /// Installed voices (all languages).
    fn voices(&self) -> BoxFuture<'_, Result<Vec<Voice>, String>>;
    /// Render `text` into the WAV file `out`.
    fn render<'a>(
        &'a self,
        text: &'a str,
        voice: Option<&'a str>,
        rate: u32,
        out: &'a Path,
    ) -> BoxFuture<'a, Result<(), String>>;
    /// Start playing `path`.
    fn play(&self, path: &Path) -> Result<Box<dyn Playing>, String>;
    /// Whether [`Engine::play`] can work even when the engine's own synthesizer cannot
    /// (Linux without espeak-ng still plays downloaded Piper voices).
    fn can_play(&self) -> Result<(), String> {
        self.check().map(|_| ())
    }
}

/// The machine's voices: `say` + `afplay` on macOS, espeak-ng or Piper + a PulseAudio,
/// PipeWire or ALSA player on Linux (lh-platform::speech).
pub struct SystemEngine {
    settings: Settings,
}

impl SystemEngine {
    pub fn new(settings: Settings) -> SystemEngine {
        SystemEngine { settings }
    }

    fn probe(&self) -> Result<SystemSpeech, String> {
        let piper = self
            .settings
            .current()
            .speech
            .piper_model
            .map(PathBuf::from);
        sys::probe(piper.as_deref()).map_err(|e| e.0)
    }
}

impl Engine for SystemEngine {
    fn check(&self) -> Result<String, String> {
        self.probe().map(|s| s.synth.name().to_string())
    }

    fn voices(&self) -> BoxFuture<'_, Result<Vec<Voice>, String>> {
        Box::pin(async move {
            let s = self.probe()?;
            if let sys::Synth::Piper { model, .. } = &s.synth {
                return Ok(vec![sys::piper_voice(model)]);
            }
            let Some((program, args)) = sys::voices_command(&s.synth) else {
                return Ok(vec![]);
            };
            let out = tokio::time::timeout(
                RENDER_TIMEOUT,
                tokio::process::Command::new(program)
                    .args(args)
                    .kill_on_drop(true)
                    .output(),
            )
            .await
            .map_err(|_| "listing voices timed out".to_string())?
            .map_err(|e| format!("cannot list voices: {e}"))?;
            let text = String::from_utf8_lossy(&out.stdout);
            Ok(match s.synth {
                sys::Synth::Say(_) => sys::parse_say_voices(&text),
                _ => sys::parse_espeak_voices(&text),
            })
        })
    }

    fn render<'a>(
        &'a self,
        text: &'a str,
        voice: Option<&'a str>,
        rate: u32,
        out: &'a Path,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let s = self.probe()?;
            let (program, args) = sys::render_command(&s.synth, voice, rate, out);
            let mut child = tokio::process::Command::new(&program)
                .args(&args)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .map_err(|e| format!("cannot start {}: {e}", s.synth.name()))?;
            if let Some(mut stdin) = child.stdin.take() {
                stdin
                    .write_all(text.as_bytes())
                    .await
                    .map_err(|e| format!("{}: {e}", s.synth.name()))?;
            }
            let out = tokio::time::timeout(RENDER_TIMEOUT, child.wait_with_output())
                .await
                .map_err(|_| format!("{} took too long", s.synth.name()))?
                .map_err(|e| format!("{}: {e}", s.synth.name()))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr);
                return Err(format!(
                    "{} failed: {}",
                    s.synth.name(),
                    err.lines().next().unwrap_or("").trim()
                ));
            }
            Ok(())
        })
    }

    fn can_play(&self) -> Result<(), String> {
        sys::player().map(|_| ()).map_err(|e| e.0)
    }

    fn play(&self, path: &Path) -> Result<Box<dyn Playing>, String> {
        let (program, args) = &sys::player().map_err(|e| e.0)?;
        let child = std::process::Command::new(program)
            .args(args)
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", program.display()))?;
        Ok(Box::new(ChildPlayer(child)))
    }
}

struct ChildPlayer(std::process::Child);

impl Playing for ChildPlayer {
    fn pause(&mut self) -> Result<(), String> {
        sys::pause(self.0.id()).map_err(|e| e.to_string())
    }

    fn resume(&mut self) -> Result<(), String> {
        sys::resume(self.0.id()).map_err(|e| e.to_string())
    }

    fn stop(&mut self) {
        // a stopped (SIGSTOP) process still dies on SIGKILL
        let _ = self.0.kill();
        let _ = self.0.wait();
    }

    fn finished(&mut self) -> bool {
        !matches!(self.0.try_wait(), Ok(None))
    }
}

impl Drop for ChildPlayer {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            self.stop();
        }
    }
}

/// The engines of this computer together: downloaded Piper voices (`piper:<id>`, rendered by
/// [`piper::Piper`]) and the system voices (`say`, espeak-ng; or a fake in tests). Voice ids
/// say which renders; both play through the system player.
pub struct LocalEngine {
    pub system: Arc<dyn Engine>,
    pub piper: Arc<piper::Piper>,
}

impl Engine for LocalEngine {
    fn check(&self) -> Result<String, String> {
        match self.system.check() {
            Ok(n) => Ok(n),
            Err(e) => {
                if !self.piper.installed().is_empty() && self.system.can_play().is_ok() {
                    Ok("piper".into())
                } else {
                    Err(e)
                }
            }
        }
    }

    fn voices(&self) -> BoxFuture<'_, Result<Vec<Voice>, String>> {
        Box::pin(async move {
            let mut out = self.piper.installed();
            match self.system.voices().await {
                Ok(v) => out.extend(v),
                Err(e) if out.is_empty() => return Err(e),
                Err(_) => {}
            }
            Ok(out)
        })
    }

    fn render<'a>(
        &'a self,
        text: &'a str,
        voice: Option<&'a str>,
        rate: u32,
        out: &'a Path,
    ) -> BoxFuture<'a, Result<(), String>> {
        match voice {
            Some(v) if v.starts_with(piper::PREFIX) => {
                Box::pin(async move { self.piper.render(text, v, rate, out).await })
            }
            _ => self.system.render(text, voice, rate, out),
        }
    }

    fn play(&self, path: &Path) -> Result<Box<dyn Playing>, String> {
        self.system.play(path)
    }

    fn can_play(&self) -> Result<(), String> {
        self.system.can_play()
    }
}

/// The routing engine (class `tts`) a voice belongs to.
pub fn engine_of(voice_id: &str) -> &'static str {
    if voice_id.starts_with(piper::PREFIX) {
        crate::routing::TTS_PIPER
    } else {
        crate::routing::TTS_SYSTEM
    }
}

/// The voice to read `lang` with when the settings name none: the engine the router picks
/// (Piper when a voice for the language is downloaded, else the system), then its best voice —
/// macOS Premium, then Enhanced voices before the compact ones. `None` for English on the
/// system engine (its default voice); `None` with nothing for the language.
pub fn default_voice(
    voices: &[Voice],
    lang: &str,
    route: impl Fn(&dyn Fn(&str) -> bool) -> Option<String>,
) -> Option<String> {
    let has = |e: &str| {
        voices
            .iter()
            .any(|v| v.lang == lang && engine_of(&v.id) == e)
    };
    let engine = route(&has)?;
    let mut of: Vec<&Voice> = voices
        .iter()
        .filter(|v| v.lang == lang && engine_of(&v.id) == engine)
        .collect();
    of.sort_by_key(|v| sys::voice_rank(&v.name)); // stable: keeps the listing order
    let best = of.first()?;
    if lang == "en" && engine == crate::routing::TTS_SYSTEM && sys::voice_rank(&best.name) == 2 {
        return None;
    }
    Some(best.id.clone())
}

/// Engine for tests: records what it was asked to read, "plays" each paragraph for
/// `paragraph_ms` (or until stopped when `hold` is set), never makes a sound.
#[derive(Default)]
pub struct FakeEngine {
    /// `(text, voice, rate)` of every rendered paragraph.
    pub spoken: Mutex<Vec<(String, Option<String>, u32)>>,
    /// Files the fake player was given (to check they are gone afterwards).
    pub files: Mutex<Vec<PathBuf>>,
    pub paragraph_ms: u64,
    /// Play until stopped.
    pub hold: AtomicBool,
    /// Pretend nothing can speak, with this message.
    pub unavailable: Option<String>,
    pub voices: Vec<Voice>,
}

impl FakeEngine {
    /// Two Russian and one English voice, 30 ms per paragraph.
    pub fn new() -> FakeEngine {
        let v = |id: &str, lang: &str, locale: &str| Voice {
            id: id.into(),
            name: id.into(),
            lang: lang.into(),
            locale: locale.into(),
        };
        FakeEngine {
            paragraph_ms: 30,
            voices: vec![
                v("Milena", "ru", "ru_RU"),
                v("Yuri (Enhanced)", "ru", "ru_RU"),
                v("Daniel", "en", "en_GB"),
                v("Thomas", "fr", "fr_FR"),
            ],
            ..FakeEngine::default()
        }
    }

    pub fn holding(self) -> FakeEngine {
        self.hold.store(true, Ordering::SeqCst);
        self
    }

    pub fn texts(&self) -> Vec<String> {
        self.spoken
            .lock()
            .expect("fake")
            .iter()
            .map(|s| s.0.clone())
            .collect()
    }
}

impl Engine for FakeEngine {
    fn check(&self) -> Result<String, String> {
        match &self.unavailable {
            Some(m) => Err(m.clone()),
            None => Ok("fake".into()),
        }
    }

    fn voices(&self) -> BoxFuture<'_, Result<Vec<Voice>, String>> {
        Box::pin(async move {
            self.check()?;
            Ok(self.voices.clone())
        })
    }

    fn render<'a>(
        &'a self,
        text: &'a str,
        voice: Option<&'a str>,
        rate: u32,
        out: &'a Path,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.check()?;
            self.spoken.lock().expect("fake").push((
                text.to_string(),
                voice.map(str::to_string),
                rate,
            ));
            // a short real WAV (a quiet tone), so a voice reply can be encoded from it
            let rate = 22_050u32;
            let samples: Vec<f32> = (0..rate as usize / 5)
                .map(|i| (i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 0.2)
                .collect();
            std::fs::write(out, lh_voice::audio::wav_bytes(&samples, rate, 1))
                .map_err(|e| e.to_string())
        })
    }

    fn play(&self, path: &Path) -> Result<Box<dyn Playing>, String> {
        self.files.lock().expect("fake").push(path.to_path_buf());
        Ok(Box::new(FakePlayer {
            left: Duration::from_millis(self.paragraph_ms),
            since: Some(Instant::now()),
            hold: self.hold.load(Ordering::SeqCst),
            stopped: false,
        }))
    }
}

struct FakePlayer {
    left: Duration,
    since: Option<Instant>,
    hold: bool,
    stopped: bool,
}

impl Playing for FakePlayer {
    fn pause(&mut self) -> Result<(), String> {
        if let Some(s) = self.since.take() {
            self.left = self.left.saturating_sub(s.elapsed());
        }
        Ok(())
    }

    fn resume(&mut self) -> Result<(), String> {
        self.since.get_or_insert_with(Instant::now);
        Ok(())
    }

    fn stop(&mut self) {
        self.stopped = true;
    }

    fn finished(&mut self) -> bool {
        self.stopped || (!self.hold && self.since.is_some_and(|s| s.elapsed() >= self.left))
    }
}

/// Why a reading cannot start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpeakError {
    /// No synthesizer or player («нет голоса: …»).
    #[error("{0}")]
    NoVoice(String),
    #[error(
        "нечего озвучить: в тексте только код, таблицы или ссылки / nothing to read: the text has only code, tables or links"
    )]
    NothingToSay,
    /// The synthesizer failed while rendering a voice reply.
    #[error("{0}")]
    Render(String),
}

/// Longest voice reply (Telegram plays long voice notes fine, but a 20-minute one is a mistake).
pub const VOICE_REPLY_MAX_MS: u64 = 15 * 60 * 1000;

/// Commands from the API to the running reading.
#[derive(Debug, Default)]
struct Shared {
    /// Bumped by every new reading and stop; a reading whose generation is old ends.
    generation: u64,
    status: SpeechStatus,
    paused: bool,
}

/// The daemon's speaker (one reading at a time).
pub struct Speaker {
    engine: Arc<dyn Engine>,
    settings: Settings,
    shared: Mutex<Shared>,
    /// Downloadable neural voices (`GET /v1/speech/voices` catalog, downloads).
    piper: std::sync::OnceLock<Arc<piper::Piper>>,
    /// Routing class `tts`: which engine reads when no voice was picked.
    router: std::sync::OnceLock<std::sync::Weak<crate::routing::Router>>,
}

impl Speaker {
    pub fn new(engine: Arc<dyn Engine>, settings: Settings) -> Arc<Speaker> {
        Arc::new(Speaker {
            engine,
            settings,
            shared: Mutex::new(Shared::default()),
            piper: std::sync::OnceLock::new(),
            router: std::sync::OnceLock::new(),
        })
    }

    /// The downloadable voices the engine reads with ([`LocalEngine`]).
    pub fn set_piper(&self, p: Arc<piper::Piper>) {
        let _ = self.piper.set(p);
    }

    pub fn set_router(&self, r: &Arc<crate::routing::Router>) {
        let _ = self.router.set(Arc::downgrade(r));
    }

    /// Start downloading a neural voice (`POST /v1/speech/voices/download`).
    pub async fn download_voice(&self, id: &str) -> Result<VoiceList, String> {
        let p = self.piper.get().ok_or("this daemon has no neural voices")?;
        p.start_download(id)?;
        Ok(self.voices().await)
    }

    /// The engine routing class `tts` picks among those `has` a voice.
    fn route_tts(&self, has: &dyn Fn(&str) -> bool) -> Option<String> {
        match self.router.get().and_then(std::sync::Weak::upgrade) {
            Some(r) => r.decide_tts(has).model,
            None => crate::routing::decide_tts(&Default::default(), None, false, has).model,
        }
    }

    /// Voices for Russian and English paragraphs: the settings' when they still exist (a
    /// deleted Piper voice falls back), else [`default_voice`].
    async fn reading_voices(&self) -> (Option<String>, Option<String>) {
        let s = self.settings.current().speech;
        let list = self.engine.voices().await.unwrap_or_default();
        let keep = |v: Option<String>| {
            v.filter(|v| !v.starts_with(piper::PREFIX) || list.iter().any(|x| &x.id == v))
        };
        let route = |has: &dyn Fn(&str) -> bool| self.route_tts(has);
        let ru = keep(s.voice).or_else(|| default_voice(&list, "ru", route));
        let en = keep(s.voice_en).or_else(|| default_voice(&list, "en", route));
        (ru, en)
    }

    /// The engine's name, or why nothing can speak.
    pub fn engine_check(&self) -> Result<String, String> {
        self.engine.check()
    }

    pub fn status(&self) -> SpeechStatus {
        self.shared.lock().expect("speech").status.clone()
    }

    /// Russian and English voices, Russian first; the message when nothing can speak.
    pub async fn voices(&self) -> VoiceList {
        let engine = match self.engine.check() {
            Ok(e) => e,
            Err(m) => {
                let (catalog, engine_bytes) = match self.piper.get() {
                    Some(p) => (p.catalog(), p.engine_bytes()),
                    None => (vec![], 0),
                };
                return VoiceList {
                    engine: None,
                    unavailable: Some(m),
                    voices: vec![],
                    catalog,
                    engine_bytes,
                    default_voice: None,
                    default_voice_en: None,
                };
            }
        };
        let (catalog, engine_bytes) = match self.piper.get() {
            Some(p) => (p.catalog(), p.engine_bytes()),
            None => (vec![], 0),
        };
        match self.engine.voices().await {
            Ok(v) => {
                let route = |has: &dyn Fn(&str) -> bool| self.route_tts(has);
                let v = sys::ru_en(v);
                // neural voices first: they are what reads by default once downloaded
                let (mut list, system): (Vec<_>, Vec<_>) =
                    v.iter().partition(|x| x.id.starts_with(piper::PREFIX));
                list.extend(system);
                VoiceList {
                    engine: Some(engine),
                    unavailable: None,
                    default_voice: default_voice(&v, "ru", route),
                    default_voice_en: default_voice(&v, "en", route),
                    voices: list
                        .into_iter()
                        .map(|v| VoiceInfo {
                            id: v.id.clone(),
                            name: v.name.clone(),
                            lang: v.lang.clone(),
                            engine: if v.id.starts_with(piper::PREFIX) {
                                "piper".into()
                            } else {
                                "system".into()
                            },
                        })
                        .collect(),
                    catalog,
                    engine_bytes,
                }
            }
            Err(m) => VoiceList {
                engine: Some(engine),
                unavailable: Some(m),
                voices: vec![],
                catalog,
                engine_bytes,
                default_voice: None,
                default_voice_en: None,
            },
        }
    }

    /// Start reading `req.text`, replacing any reading in progress. Returns at once; the
    /// reading runs in the background.
    pub async fn speak(self: &Arc<Self>, req: SpeakRequest) -> Result<SpeechStatus, SpeakError> {
        self.engine.check().map_err(SpeakError::NoVoice)?;
        let paragraphs = text::prepare(&req.text);
        if paragraphs.is_empty() {
            return Err(SpeakError::NothingToSay);
        }
        let s = self.settings.current().speech;
        let rate = req.rate.unwrap_or(s.rate);
        let (voice_ru, voice_en) = match req.voice {
            Some(v) => (Some(v.clone()), Some(v)),
            None => self.reading_voices().await,
        };
        let paragraphs = text::split_first_sentence(paragraphs);
        let generation = {
            let mut sh = self.shared.lock().expect("speech");
            sh.generation += 1;
            sh.paused = false;
            sh.status = SpeechStatus {
                state: SpeechState::Preparing,
                source: req.source,
                paragraph: 0,
                paragraphs: paragraphs.len(),
                progress: 0.0,
                error: None,
            };
            sh.generation
        };
        tracing::info!(paragraphs = paragraphs.len(), "speech: reading started");
        let started = Instant::now();
        let me = self.clone();
        tokio::spawn(async move {
            let voices = Voices {
                ru: voice_ru,
                en: voice_en,
                rate,
            };
            let result = me.run(generation, paragraphs, voices, started).await;
            let mut sh = me.shared.lock().expect("speech");
            if sh.generation == generation {
                sh.status.state = SpeechState::Idle;
                sh.paused = false;
                match result {
                    Ok(()) => sh.status.progress = 1.0,
                    Err(e) => {
                        tracing::warn!("speech: {e}");
                        sh.status.error = Some(e);
                    }
                }
            }
        });
        Ok(self.status())
    }

    /// Render `text` with the reading's voices and rate into 16 kHz mono samples, without
    /// playing it (Telegram voice replies; change add-telegram-voice). Paragraphs are joined
    /// with a short pause; the WAV files live in a private temporary folder that is removed
    /// before this returns. Does not touch the reading in progress.
    pub async fn render_voice(&self, text: &str) -> Result<lh_voice::Pcm, SpeakError> {
        self.engine.check().map_err(SpeakError::NoVoice)?;
        let paragraphs = text::prepare(text);
        if paragraphs.is_empty() {
            return Err(SpeakError::NothingToSay);
        }
        let s = self.settings.current().speech;
        let (ru, en) = self.reading_voices().await;
        let voices = Voices {
            ru,
            en,
            rate: s.rate,
        };
        let dir = tempfile::Builder::new()
            .prefix("lh-voice-reply-")
            .tempdir()
            .map_err(|e| SpeakError::Render(format!("cannot create a temporary folder: {e}")))?;
        let gap = vec![0f32; lh_voice::SAMPLE_RATE as usize * 3 / 10];
        let mut out: Vec<f32> = Vec::new();
        for (i, p) in paragraphs.iter().enumerate() {
            let path = dir.path().join(format!("p{i}.wav"));
            let voice = match p.lang {
                Lang::Ru => voices.ru.as_deref(),
                Lang::En => voices.en.as_deref(),
            };
            self.engine
                .render(&p.text, voice, voices.rate, &path)
                .await
                .map_err(SpeakError::Render)?;
            let bytes = std::fs::read(&path).map_err(|e| SpeakError::Render(e.to_string()))?;
            let _ = std::fs::remove_file(&path);
            let pcm = tokio::task::spawn_blocking(move || {
                lh_voice::audio::decode(&bytes, Some("audio/wav"), VOICE_REPLY_MAX_MS)
            })
            .await
            .map_err(|e| SpeakError::Render(e.to_string()))?
            .map_err(|e| SpeakError::Render(e.to_string()))?;
            if !out.is_empty() {
                out.extend_from_slice(&gap);
            }
            out.extend_from_slice(&pcm.samples);
            if out.len() as u64 * 1000 / lh_voice::SAMPLE_RATE as u64 > VOICE_REPLY_MAX_MS {
                return Err(SpeakError::Render(
                    "the text is too long for one voice message".into(),
                ));
            }
        }
        tracing::info!(
            paragraphs = paragraphs.len(),
            "speech: voice reply rendered"
        );
        Ok(lh_voice::Pcm { samples: out })
    }

    pub fn pause(&self) -> SpeechStatus {
        let mut sh = self.shared.lock().expect("speech");
        if matches!(
            sh.status.state,
            SpeechState::Playing | SpeechState::Preparing
        ) {
            sh.paused = true;
            sh.status.state = SpeechState::Paused;
        }
        sh.status.clone()
    }

    pub fn resume(&self) -> SpeechStatus {
        let mut sh = self.shared.lock().expect("speech");
        if sh.status.state == SpeechState::Paused {
            sh.paused = false;
            sh.status.state = SpeechState::Playing;
        }
        sh.status.clone()
    }

    /// Stop the reading in progress (no-op when idle).
    pub fn stop(&self) -> SpeechStatus {
        let mut sh = self.shared.lock().expect("speech");
        if sh.status.state != SpeechState::Idle {
            sh.generation += 1;
            sh.paused = false;
            sh.status.state = SpeechState::Idle;
            tracing::info!("speech: stopped");
        }
        sh.status.clone()
    }

    fn current(&self, generation: u64) -> Option<bool> {
        let sh = self.shared.lock().expect("speech");
        (sh.generation == generation).then_some(sh.paused)
    }

    fn update(&self, generation: u64, f: impl FnOnce(&mut SpeechStatus)) {
        let mut sh = self.shared.lock().expect("speech");
        if sh.generation == generation {
            f(&mut sh.status);
        }
    }

    async fn run(
        self: &Arc<Self>,
        generation: u64,
        paragraphs: Vec<Paragraph>,
        voices: Voices,
        started: Instant,
    ) -> Result<(), String> {
        // private folder, removed with everything in it when the reading ends
        let dir = tempfile::Builder::new()
            .prefix("lh-speech-")
            .tempdir()
            .map_err(|e| format!("cannot create a temporary folder: {e}"))?;
        let n = paragraphs.len();
        let file = |i: usize| dir.path().join(format!("p{i}.wav"));
        let mut next: Option<tokio::task::JoinHandle<Result<(), String>>> =
            Some(self.render_task(&paragraphs[0], &voices, file(0)));
        for i in 0..n {
            let Some(render) = next.take() else { break };
            let rendered = render.await.map_err(|e| e.to_string())?;
            if self.current(generation).is_none() {
                return Ok(());
            }
            rendered?;
            if i == 0 {
                // first-audio latency (ADR 0009 amendment): the request to the first sound
                let voice = match paragraphs[0].lang {
                    Lang::Ru => voices.ru.as_deref(),
                    Lang::En => voices.en.as_deref(),
                };
                tracing::info!(
                    ms = started.elapsed().as_millis() as u64,
                    engine = engine_of(voice.unwrap_or("")),
                    "speech: first audio ready"
                );
            }
            if i + 1 < n {
                next = Some(self.render_task(&paragraphs[i + 1], &voices, file(i + 1)));
            }
            let path = file(i);
            let played = self.play_one(generation, &path, i, n).await;
            let _ = std::fs::remove_file(&path);
            if !played? {
                if let Some(t) = next.take() {
                    t.abort();
                }
                return Ok(());
            }
        }
        Ok(())
    }

    fn render_task(
        &self,
        p: &Paragraph,
        v: &Voices,
        out: PathBuf,
    ) -> tokio::task::JoinHandle<Result<(), String>> {
        let engine = self.engine.clone();
        let text = p.text.clone();
        let voice = match p.lang {
            Lang::Ru => v.ru.clone(),
            Lang::En => v.en.clone(),
        };
        let rate = v.rate;
        tokio::spawn(async move { engine.render(&text, voice.as_deref(), rate, &out).await })
    }

    /// Play paragraph `i` of `n`; `Ok(false)` when the reading was stopped or replaced.
    async fn play_one(
        &self,
        generation: u64,
        path: &Path,
        i: usize,
        n: usize,
    ) -> Result<bool, String> {
        let length = std::fs::read(path)
            .ok()
            .and_then(|b| sys::wav_duration(&b))
            .filter(|d| !d.is_zero());
        // wait while paused before the first sound
        loop {
            match self.current(generation) {
                None => return Ok(false),
                Some(true) => tokio::time::sleep(TICK).await,
                Some(false) => break,
            }
        }
        let mut player = self.engine.play(path)?;
        self.update(generation, |s| {
            s.state = SpeechState::Playing;
            s.paragraph = i;
            s.progress = i as f64 / n as f64;
        });
        let mut paused = false;
        let mut played = Duration::ZERO;
        let mut since = Instant::now();
        loop {
            tokio::time::sleep(TICK).await;
            match self.current(generation) {
                None => {
                    player.stop();
                    return Ok(false);
                }
                Some(p) if p != paused => {
                    paused = p;
                    if p {
                        played += since.elapsed();
                        player.pause()?;
                    } else {
                        since = Instant::now();
                        player.resume()?;
                    }
                }
                Some(_) => {}
            }
            if !paused && player.finished() {
                return Ok(true);
            }
            if let Some(len) = length {
                let now = played
                    + if paused {
                        Duration::ZERO
                    } else {
                        since.elapsed()
                    };
                let part = (now.as_secs_f64() / len.as_secs_f64()).min(1.0);
                self.update(generation, |s| s.progress = (i as f64 + part) / n as f64);
            }
        }
    }
}

struct Voices {
    ru: Option<String>,
    en: Option<String>,
    rate: u32,
}

/// The latest user message asks to hear something (the `speak` tool runs only then).
pub fn asked_to_speak(user_text: &str) -> bool {
    let t = user_text.to_lowercase();
    [
        "вслух",
        "озвуч",
        "голосом",
        "/say",
        "aloud",
        "out loud",
        "speak",
        "say it",
    ]
    .iter()
    .any(|w| t.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speaker(engine: Arc<FakeEngine>) -> (Arc<Speaker>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings::load(dir.path());
        (Speaker::new(engine, s), dir)
    }

    async fn wait_idle(s: &Speaker) {
        for _ in 0..200 {
            if s.status().state == SpeechState::Idle {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("still speaking: {:?}", s.status());
    }

    fn req(text: &str) -> SpeakRequest {
        SpeakRequest {
            text: text.into(),
            source: Some("m1".into()),
            ..SpeakRequest::default()
        }
    }

    /// add-tts "Long text read by paragraphs".
    #[tokio::test]
    async fn long_text_read_by_paragraphs() {
        let e = Arc::new(FakeEngine::new());
        let (s, _d) = speaker(e.clone());
        let st = s
            .speak(req("Первый абзац.\n\n```\ncode\n```\n\nSecond paragraph."))
            .await
            .unwrap();
        assert_eq!(st.paragraphs, 2);
        assert_eq!(st.source.as_deref(), Some("m1"));
        wait_idle(&s).await;
        let spoken = e.spoken.lock().unwrap().clone();
        assert_eq!(
            spoken,
            [
                (
                    "Первый абзац.".to_string(),
                    Some("Yuri (Enhanced)".to_string()),
                    180
                ),
                ("Second paragraph.".to_string(), None, 180),
            ]
        );
        assert_eq!(s.status().progress, 1.0);
        // nothing stored after playback
        let files = e.files.lock().unwrap().clone();
        assert_eq!(files.len(), 2);
        assert!(files.iter().all(|f| !f.exists()), "{files:?}");
        assert!(!files[0].parent().unwrap().exists());
    }

    /// add-tts "Pause, resume and stop".
    #[tokio::test]
    async fn pause_resume_and_stop() {
        let e = Arc::new(FakeEngine::new().holding());
        let (s, _d) = speaker(e.clone());
        s.speak(req("Раз.\n\nДва.")).await.unwrap();
        for _ in 0..100 {
            if s.status().state == SpeechState::Playing {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(s.status().state, SpeechState::Playing);
        assert_eq!(s.pause().state, SpeechState::Paused);
        assert_eq!(s.resume().state, SpeechState::Playing);
        assert_eq!(s.stop().state, SpeechState::Idle);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(s.status().state, SpeechState::Idle);
        // the second paragraph was rendered ahead but never played
        assert_eq!(e.files.lock().unwrap().len(), 1);
    }

    /// add-tts "No voice on Linux" (daemon side).
    #[tokio::test]
    async fn no_voice_is_an_error_and_an_empty_list() {
        let e = Arc::new(FakeEngine {
            unavailable: Some("нет голоса: установите espeak-ng".into()),
            ..FakeEngine::new()
        });
        let (s, _d) = speaker(e);
        let err = s.speak(req("Привет")).await.unwrap_err();
        assert!(matches!(err, SpeakError::NoVoice(m) if m.starts_with("нет голоса")));
        let v = s.voices().await;
        assert!(v.voices.is_empty() && v.unavailable.is_some());
    }

    #[tokio::test]
    async fn voices_are_russian_and_english_only() {
        let (s, _d) = speaker(Arc::new(FakeEngine::new()));
        let v = s.voices().await;
        let ids: Vec<_> = v.voices.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["Milena", "Yuri (Enhanced)", "Daniel"]);
        assert!(matches!(
            s.speak(req("```\nx\n```")).await,
            Err(SpeakError::NothingToSay)
        ));
    }

    fn voice(id: &str, lang: &str) -> Voice {
        Voice {
            id: id.into(),
            name: id.into(),
            lang: lang.into(),
            locale: String::new(),
        }
    }

    /// simplify-voice-ux "macOS enhanced voices are picked up automatically".
    #[test]
    fn default_voice_prefers_piper_then_premium_then_enhanced() {
        let route = |has: &dyn Fn(&str) -> bool| {
            crate::routing::decide_tts(&Default::default(), None, false, has).model
        };
        let sys_only = [
            voice("Milena", "ru"),
            voice("Milena (Enhanced)", "ru"),
            voice("Yuri (Premium)", "ru"),
            voice("Samantha", "en"),
        ];
        assert_eq!(
            default_voice(&sys_only, "ru", route).as_deref(),
            Some("Yuri (Premium)")
        );
        // English compact voices: the engine's own default
        assert_eq!(default_voice(&sys_only, "en", route), None);
        let mut with_en = sys_only.to_vec();
        with_en.push(voice("Ava (Premium)", "en"));
        assert_eq!(
            default_voice(&with_en, "en", route).as_deref(),
            Some("Ava (Premium)")
        );
        let mut all = vec![voice("piper:ru_RU-denis-medium", "ru")];
        all.extend(sys_only);
        assert_eq!(
            default_voice(&all, "ru", route).as_deref(),
            Some("piper:ru_RU-denis-medium")
        );
        assert_eq!(default_voice(&all, "en", route), None);
        assert_eq!(default_voice(&[], "ru", route), None);
    }

    /// A Piper voice installed by hand (markers matching a test catalog) with a fake helper.
    #[cfg(unix)]
    fn fake_piper(cache: &Path) -> Arc<piper::Piper> {
        use piper::{Archive, Catalog, VoiceSpec};
        let a = |sha: &str| Archive {
            path: "x".into(),
            bytes: 1,
            sha256: sha.into(),
        };
        let root = cache.join(piper::DIR);
        for (dir, sha) in [
            ("runtime", "r"),
            ("espeak-ng-data", "e"),
            ("voices/ru_RU-irina-medium", "v"),
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            std::fs::write(root.join(dir).join(".sha256"), sha).unwrap();
        }
        std::fs::create_dir_all(root.join("runtime/bin")).unwrap();
        let wav: Vec<f32> = (0..8_820)
            .map(|i| (i as f32 / 22_050.0 * 300.0 * std::f32::consts::TAU).sin() * 0.3)
            .collect();
        std::fs::write(
            root.join("runtime/tone.wav"),
            lh_voice::audio::wav_bytes(&wav, 22_050, 1),
        )
        .unwrap();
        let prog = root.join("runtime/bin").join(piper::PROGRAM);
        std::fs::write(
            &prog,
            "#!/bin/sh\nd=\"$(dirname \"$0\")/..\"\nfor a in \"$@\"; do case \"$a\" in --output-filename=*) o=\"${a#--output-filename=}\";; esac; done\necho \"$@\" >> \"$d/calls.log\"\ncp \"$d/tone.wav\" \"$o\"\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
        piper::Piper::new(
            cache,
            Catalog {
                base_url: "http://127.0.0.1:9".into(),
                runtime: Some(a("r")),
                espeak: a("e"),
                voices: vec![VoiceSpec {
                    id: "ru_RU-irina-medium".into(),
                    name: "Ирина".into(),
                    lang: "ru".into(),
                    gender: "female".into(),
                    archive: a("v"),
                }],
            },
        )
    }

    /// simplify-voice-ux "Telegram voice replies use the chosen engine".
    #[cfg(unix)]
    #[tokio::test]
    async fn voice_reply_renders_with_the_piper_voice() {
        let dir = tempfile::tempdir().unwrap();
        let p = fake_piper(dir.path());
        let fake = Arc::new(FakeEngine::new());
        let engine = Arc::new(LocalEngine {
            system: fake.clone(),
            piper: p.clone(),
        });
        let s = Speaker::new(engine, Settings::load(dir.path()));
        s.set_piper(p);
        let pcm = s
            .render_voice("Ответ готов: встреча в 15:00.\n\nSee you.")
            .await
            .unwrap();
        // 0.4 s tone at 22.05 kHz → 16 kHz, a 0.3 s gap, the fake system voice's 0.2 s
        let ms = pcm.samples.len() as u64 * 1000 / u64::from(lh_voice::SAMPLE_RATE);
        assert!((850..=950).contains(&ms), "{ms} ms");
        let calls =
            std::fs::read_to_string(dir.path().join(piper::DIR).join("runtime/calls.log")).unwrap();
        assert!(
            calls.contains("Ответ готов: встреча в 15 ноль-ноль."),
            "{calls}"
        );
        assert_eq!(fake.texts(), ["See you."]);
        // the voice list shows the neural voice first and as the default
        let v = s.voices().await;
        assert_eq!(v.voices[0].id, "piper:ru_RU-irina-medium");
        assert_eq!(v.default_voice.as_deref(), Some("piper:ru_RU-irina-medium"));
        assert_eq!(v.catalog[0].state, "ready");
    }

    /// The real `say` renders a WAV without playing it (macOS only; no sound).
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn system_engine_renders_with_say() {
        let dir = tempfile::tempdir().unwrap();
        let e = SystemEngine::new(Settings::load(dir.path()));
        assert_eq!(e.check().unwrap(), "say");
        let voices = e.voices().await.unwrap();
        assert!(!voices.is_empty());
        let out = dir.path().join("t.wav");
        e.render("Проверка связи.", None, 200, &out).await.unwrap();
        let len = sys::wav_duration(&std::fs::read(&out).unwrap()).unwrap();
        assert!(len > Duration::from_millis(200), "{len:?}");
    }

    #[test]
    fn explicit_requests() {
        assert!(asked_to_speak("Прочитай вслух последний ответ"));
        assert!(asked_to_speak("озвучь это"));
        assert!(asked_to_speak("Read it aloud please"));
        assert!(!asked_to_speak("прочитай файл README"));
        assert!(!asked_to_speak("сделай отчёт"));
    }
}
