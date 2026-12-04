//! Voice input: speech recognition for the app, the CLI and (later) Telegram
//! (change add-voice-input; spec: voice-input; ADR 0009).
//!
//! - The recognizer is chosen by the router (class `stt`, [`crate::routing::decide_stt`]):
//!   local whisper.cpp by default, `local-only` projects never leave the machine.
//! - Uploads are decoded in memory and dropped when the request ends: audio is never written
//!   to disk (spec: "Audio is not kept").
//! - The model (`voice_input.model`, `small` by default) is downloaded on request into
//!   `<cache>/stt/` with progress and a SHA-256 check, warmed up once (Metal compiles its
//!   shaders on the first run), and unloaded after `voice_input.unload_after_seconds` idle.
//! - The text is returned to the caller; dates in it are handled when the user sends it
//!   (capture and chat already run the temporal engine).

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use futures::StreamExt;
use lh_proto::voice::{
    STT_BAD_AUDIO, STT_DOWNLOADING, STT_FAILED, STT_MISSING, STT_MODEL_MISSING, STT_READY,
    STT_UNAVAILABLE, SttModelInfo, SttModelStatus, SttResult,
};
use lh_voice::models::{self, ModelSpec};
use lh_voice::{Language, Pcm, Request, Transcriber, VoiceError};
use tokio::io::AsyncWriteExt;

use crate::people::People;
use crate::routing::Router;
use crate::settings::Settings;
use crate::workspaces::Workspaces;

/// Upload limit of `POST /v1/stt` (30 min of 16 kHz WAV is ~58 MB; compressed far less).
pub const MAX_UPLOAD: usize = 64 * 1024 * 1024;

/// Terms Whisper mishears without a hint (ADR 0009, «Подсказка со словарём»).
const BASE_VOCABULARY: &str =
    "Little Helper, OpenSpec, ГОСТ, Telegram, Kubernetes, Docker, iCal, пул-реквест, созвон";
/// Longest prompt we build (Whisper takes ~224 tokens of prompt).
const MAX_PROMPT_CHARS: usize = 600;

#[derive(Debug, thiserror::Error)]
pub enum SttError {
    /// No recognizer may be used; `missing` when only the model download is lacking.
    #[error("{message}")]
    Unavailable { missing: bool, message: String },
    #[error("{0}")]
    BadAudio(String),
    #[error("the recording is longer than {0} s")]
    TooLong(u64),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Internal(String),
}

impl SttError {
    pub fn code(&self) -> &'static str {
        match self {
            SttError::Unavailable { missing: true, .. } => STT_MODEL_MISSING,
            SttError::Unavailable { .. } => STT_UNAVAILABLE,
            SttError::BadAudio(_) | SttError::TooLong(_) => STT_BAD_AUDIO,
            SttError::Invalid(_) => "invalid_request",
            SttError::Internal(_) => "internal",
        }
    }
}

/// Download progress of one model.
#[derive(Debug, Clone, Default)]
struct Download {
    model: String,
    running: bool,
    downloaded: u64,
    error: Option<String>,
}

/// A recognizer for builds without whisper.cpp.
pub struct NoEngine;

impl Transcriber for NoEngine {
    fn transcribe(
        &self,
        _: &std::path::Path,
        _: &Request,
    ) -> Result<lh_voice::Transcript, VoiceError> {
        Err(VoiceError::Engine(
            "this build has no speech recognizer (feature `whisper`)".into(),
        ))
    }
    fn loaded(&self) -> bool {
        false
    }
    fn unload(&self) {}
}

/// The default engine of this build.
pub fn default_engine() -> Arc<dyn Transcriber> {
    #[cfg(feature = "whisper")]
    {
        Arc::new(lh_voice::whisper::Whisper::new())
    }
    #[cfg(not(feature = "whisper"))]
    {
        Arc::new(NoEngine)
    }
}

pub struct Voice {
    cache_dir: PathBuf,
    settings: Settings,
    router: Arc<Router>,
    engine: Arc<dyn Transcriber>,
    base_url: String,
    /// Offered models ([`models::MODELS`]; tests use small fake files).
    catalog: Vec<ModelSpec>,
    download: Mutex<Download>,
    last_used: Mutex<Instant>,
    /// One recognition at a time (the model uses all GPU/CPU it gets).
    busy: tokio::sync::Mutex<()>,
    people: OnceLock<Weak<People>>,
    workspaces: OnceLock<Weak<Workspaces>>,
    me: OnceLock<Weak<Voice>>,
}

impl Voice {
    pub fn new(
        cache_dir: PathBuf,
        settings: Settings,
        router: Arc<Router>,
        engine: Arc<dyn Transcriber>,
        base_url: Option<String>,
        catalog: Option<Vec<ModelSpec>>,
    ) -> Arc<Voice> {
        let v = Arc::new(Voice {
            cache_dir,
            settings,
            router,
            engine,
            base_url: base_url
                .unwrap_or_else(|| models::BASE_URL.to_string())
                .trim_end_matches('/')
                .to_string(),
            catalog: catalog.unwrap_or_else(|| models::MODELS.to_vec()),
            download: Mutex::new(Download::default()),
            last_used: Mutex::new(Instant::now()),
            busy: tokio::sync::Mutex::new(()),
            people: OnceLock::new(),
            workspaces: OnceLock::new(),
            me: OnceLock::new(),
        });
        let _ = v.me.set(Arc::downgrade(&v));
        v
    }

    /// Names of people and projects become the recognition vocabulary.
    pub fn set_vocabulary_sources(&self, people: &Arc<People>, workspaces: &Arc<Workspaces>) {
        let _ = self.people.set(Arc::downgrade(people));
        let _ = self.workspaces.set(Arc::downgrade(workspaces));
    }

    fn find(&self, id: &str) -> Option<ModelSpec> {
        self.catalog.iter().copied().find(|m| m.id == id)
    }

    fn model_spec(&self) -> ModelSpec {
        self.find(&self.settings.current().voice_input.model)
            .or_else(|| self.find(models::DEFAULT_MODEL))
            .or_else(|| self.catalog.first().copied())
            .expect("a speech model")
    }

    /// The file exists with the expected size (the hash was checked when it was downloaded).
    fn ready(&self, m: &ModelSpec) -> bool {
        std::fs::metadata(models::path(&self.cache_dir, m)).is_ok_and(|md| md.len() == m.bytes)
    }

    /// `GET /v1/stt/model`.
    pub fn status(&self) -> SttModelStatus {
        let m = self.model_spec();
        let d = self.download.lock().expect("download").clone();
        let this = d.model == m.id;
        let state = if self.ready(&m) {
            STT_READY
        } else if this && d.running {
            STT_DOWNLOADING
        } else if this && d.error.is_some() {
            STT_FAILED
        } else {
            STT_MISSING
        };
        SttModelStatus {
            model: m.id.to_string(),
            state: state.to_string(),
            downloaded: if self.ready(&m) {
                m.bytes
            } else if this {
                d.downloaded
            } else {
                0
            },
            total: m.bytes,
            error: if this && state == STT_FAILED {
                d.error
            } else {
                None
            },
            loaded: self.engine.loaded(),
            dir: self.cache_dir.join(models::DIR).display().to_string(),
            models: self
                .catalog
                .iter()
                .map(|x| SttModelInfo {
                    id: x.id.to_string(),
                    bytes: x.bytes,
                    ready: self.ready(x),
                })
                .collect(),
        }
    }

    /// `POST /v1/stt/model`: start downloading `model` (default: the settings' model) unless
    /// it is ready or already downloading. Returns the status right after.
    pub fn start_download(&self, model: Option<&str>) -> Result<SttModelStatus, SttError> {
        let m = match model {
            Some(id) => self.find(id).ok_or_else(|| {
                SttError::Invalid(format!("unknown model `{id}`; use small or medium-q5_0"))
            })?,
            None => self.model_spec(),
        };
        if !self.ready(&m) {
            let mut d = self.download.lock().expect("download");
            if !d.running {
                *d = Download {
                    model: m.id.to_string(),
                    running: true,
                    downloaded: 0,
                    error: None,
                };
                let me = self.me.get().and_then(Weak::upgrade).expect("voice");
                tokio::spawn(async move {
                    let r = me.fetch(&m).await;
                    let mut d = me.download.lock().expect("download");
                    d.running = false;
                    match r {
                        Ok(()) => {
                            tracing::info!(model = m.id, "stt: model downloaded");
                            drop(d);
                            me.warm_up();
                        }
                        Err(e) => {
                            tracing::warn!(model = m.id, "stt: model download failed: {e}");
                            d.error = Some(e);
                        }
                    }
                });
            }
        }
        Ok(self.status())
    }

    async fn fetch(&self, m: &ModelSpec) -> Result<(), String> {
        lh_models::client::init_tls();
        let dir = self.cache_dir.join(models::DIR);
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        let part = models::part_path(&self.cache_dir, m);
        let r = self.fetch_to(m, &part).await;
        if r.is_err() {
            let _ = tokio::fs::remove_file(&part).await;
        }
        r
    }

    async fn fetch_to(&self, m: &ModelSpec, part: &std::path::Path) -> Result<(), String> {
        let url = format!("{}/{}", self.base_url, m.file);
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;
        let resp = http
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("{url}: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("{url}: HTTP {}", resp.status()));
        }
        let mut f = tokio::fs::File::create(part)
            .await
            .map_err(|e| format!("{}: {e}", part.display()))?;
        let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
        let mut n: u64 = 0;
        let mut body = resp.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|e| format!("{url}: {e}"))?;
            n += chunk.len() as u64;
            if n > m.bytes {
                return Err(format!("{url}: larger than the expected {} bytes", m.bytes));
            }
            hash.update(&chunk);
            f.write_all(&chunk)
                .await
                .map_err(|e| format!("{}: {e}", part.display()))?;
            self.download.lock().expect("download").downloaded = n;
        }
        f.flush().await.map_err(|e| e.to_string())?;
        drop(f);
        if n != m.bytes {
            return Err(format!(
                "{url}: got {n} bytes, expected {} (interrupted?)",
                m.bytes
            ));
        }
        let got: String = hash
            .finish()
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if got != m.sha256 {
            return Err(format!("{url}: SHA-256 mismatch ({got})"));
        }
        tokio::fs::rename(part, models::path(&self.cache_dir, m))
            .await
            .map_err(|e| e.to_string())
    }

    /// Load the model and run it once on silence in the background: the first Metal run
    /// compiles shaders (~45 s, ADR 0009), better now than on the user's first recording.
    pub fn warm_up(&self) {
        let m = self.model_spec();
        if !self.ready(&m) {
            return;
        }
        let Some(me) = self.me.get().and_then(Weak::upgrade) else {
            return;
        };
        tokio::spawn(async move {
            let _busy = me.busy.lock().await;
            let engine = me.engine.clone();
            let path = models::path(&me.cache_dir, &m);
            let started = Instant::now();
            let r = tokio::task::spawn_blocking(move || {
                let pcm = Pcm {
                    samples: vec![0.0; lh_voice::SAMPLE_RATE as usize],
                };
                engine.transcribe(
                    &path,
                    &Request {
                        pcm: &pcm,
                        language: Language::Auto,
                        prompt: None,
                    },
                )
            })
            .await;
            match r {
                Ok(Ok(_)) => {
                    tracing::info!(ms = started.elapsed().as_millis() as u64, "stt: warmed up")
                }
                Ok(Err(e)) => tracing::warn!("stt: warm-up failed: {e}"),
                Err(e) => tracing::warn!("stt: warm-up panicked: {e}"),
            }
            drop(_busy);
            me.schedule_unload();
        });
    }

    /// Unload the model once it has been idle for `voice_input.unload_after_seconds`.
    fn schedule_unload(&self) {
        *self.last_used.lock().expect("last used") = Instant::now();
        let idle = Duration::from_secs(u64::from(
            self.settings.current().voice_input.unload_after_seconds,
        ));
        let Some(me) = self.me.get().map(Weak::clone) else {
            return;
        };
        tokio::spawn(async move {
            tokio::time::sleep(idle).await;
            let Some(me) = me.upgrade() else { return };
            let Ok(_busy) = me.busy.try_lock() else {
                return;
            };
            if me.last_used.lock().expect("last used").elapsed() >= idle && me.engine.loaded() {
                me.engine.unload();
                tracing::info!("stt: model unloaded after {} s idle", idle.as_secs());
            }
        });
    }

    /// Recognition vocabulary: fixed terms, people, projects.
    async fn prompt(&self) -> String {
        let mut words: Vec<String> = Vec::new();
        if let Some(p) = self.people.get().and_then(Weak::upgrade)
            && let Ok(list) = p.list(Some("all"), None).await
        {
            words.extend(list.people.into_iter().map(|x| x.name));
        }
        if let Some(w) = self.workspaces.get().and_then(Weak::upgrade)
            && let Ok(list) = w.list().await
        {
            words.extend(list.into_iter().map(|x| x.name));
        }
        vocabulary(&words)
    }

    /// Recognize `audio` (`mime` is a hint). `language`: `auto` (default from settings), `ru`
    /// or `en`; `workspace`: the project the text goes to (its privacy applies).
    pub async fn transcribe(
        &self,
        audio: Vec<u8>,
        mime: Option<String>,
        language: Option<&str>,
        workspace: Option<&str>,
    ) -> Result<SttResult, SttError> {
        let cfg = self.settings.current().voice_input;
        let lang_s = language.unwrap_or(cfg.language.as_str());
        let language = Language::parse(lang_s).ok_or_else(|| {
            SttError::Invalid(format!("`language`: use auto, ru or en, not `{lang_s}`"))
        })?;
        let workspace = match workspace.map(str::trim).filter(|w| !w.is_empty()) {
            None => None,
            Some(w) => Some(
                self.router
                    .workspace_id(w)
                    .await
                    .ok_or_else(|| SttError::Invalid(format!("unknown project `{w}`")))?,
            ),
        };
        let m = self.model_spec();
        let ready = self.ready(&m);
        let route = self.router.decide_stt(workspace.as_deref(), ready).await;
        let Some(engine_id) = route.model.clone() else {
            // the local engine was allowed and only its model is lacking
            let missing = !ready
                && route
                    .steps
                    .iter()
                    .any(|s| s.detail.ends_with(crate::routing::STT_NOT_DOWNLOADED));
            return Err(SttError::Unavailable {
                missing,
                message: route.notice.clone().unwrap_or_default(),
            });
        };
        let max_ms = u64::from(cfg.max_seconds) * 1000;
        let pcm = tokio::task::spawn_blocking(move || {
            // `audio` is moved here and dropped with this closure: nothing reaches the disk
            lh_voice::audio::decode(&audio, mime.as_deref(), max_ms)
        })
        .await
        .map_err(|e| SttError::Internal(e.to_string()))?
        .map_err(|e| match e {
            VoiceError::TooLong { max_ms } => SttError::TooLong(max_ms / 1000),
            VoiceError::Empty => SttError::BadAudio("the recording is empty".into()),
            e => SttError::BadAudio(e.to_string()),
        })?;
        let duration_ms = pcm.duration_ms();
        // leading and trailing silence cut off (VAD): less to decode, no words invented on a
        // quiet tail of a hands-free recording; nothing left → nothing was said
        let pcm = lh_voice::vad::trim(&pcm);
        if pcm.samples.is_empty() {
            tracing::info!(duration_ms, "stt: no speech in the recording");
            return Ok(SttResult {
                text: String::new(),
                language: language.code().unwrap_or("ru").to_string(),
                duration_ms,
                elapsed_ms: 0,
                engine: engine_id,
                model: m.id.to_string(),
                route,
            });
        }
        let prompt = self.prompt().await;
        let _busy = self.busy.lock().await;
        let engine = self.engine.clone();
        let path = models::path(&self.cache_dir, &m);
        let started = Instant::now();
        let t = tokio::task::spawn_blocking(move || {
            engine.transcribe(
                &path,
                &Request {
                    pcm: &pcm,
                    language,
                    prompt: Some(prompt),
                },
            )
        })
        .await
        .map_err(|e| SttError::Internal(e.to_string()))?
        .map_err(|e| SttError::Internal(e.to_string()))?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        drop(_busy);
        self.schedule_unload();
        tracing::info!(
            duration_ms,
            elapsed_ms,
            language = %t.language,
            chars = t.text.chars().count(),
            "stt: recognized"
        );
        Ok(SttResult {
            text: t.text,
            language: t.language,
            duration_ms,
            elapsed_ms,
            engine: engine_id,
            model: m.id.to_string(),
            route,
        })
    }
}

/// The initial prompt: base terms, then the given names, deduplicated, cut at
/// [`MAX_PROMPT_CHARS`].
pub fn vocabulary(names: &[String]) -> String {
    let mut out = BASE_VOCABULARY.to_string();
    let mut seen: std::collections::HashSet<String> =
        out.split(", ").map(|s| s.to_lowercase()).collect();
    for n in names {
        let n = n.trim();
        if n.is_empty() || !seen.insert(n.to_lowercase()) {
            continue;
        }
        if out.chars().count() + n.chars().count() + 2 > MAX_PROMPT_CHARS {
            break;
        }
        out.push_str(", ");
        out.push_str(n);
    }
    out.push('.');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vocabulary_dedupes_and_is_bounded() {
        let v = vocabulary(&["Иван Петров".into(), "иван петров".into(), "Docker".into()]);
        assert!(v.starts_with("Little Helper, OpenSpec"));
        assert_eq!(v.matches("Иван Петров").count(), 1);
        assert_eq!(v.matches("Docker").count(), 1);
        let many: Vec<String> = (0..500).map(|i| format!("Имя{i}")).collect();
        assert!(vocabulary(&many).chars().count() <= MAX_PROMPT_CHARS + 1);
    }
}
