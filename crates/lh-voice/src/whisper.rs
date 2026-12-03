//! whisper.cpp through whisper-rs: Metal and flash attention on macOS, CPU elsewhere
//! (ADR 0009). The model stays loaded between calls; the daemon unloads it after a minute idle.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::{Language, Request, SILENCE_RMS, Transcriber, Transcript, VoiceError, clean_text};

/// The whisper.cpp engine.
#[derive(Default)]
pub struct Whisper {
    ctx: Mutex<Option<(PathBuf, WhisperContext)>>,
}

impl Whisper {
    pub fn new() -> Whisper {
        // whisper.cpp logs through `tracing` instead of stderr
        whisper_rs::install_logging_hooks();
        Whisper::default()
    }
}

fn threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 4)
}

fn load(model: &Path) -> Result<WhisperContext, VoiceError> {
    let mut p = WhisperContextParameters::default();
    p.use_gpu(cfg!(target_os = "macos"));
    p.flash_attn(true);
    let path = model
        .to_str()
        .ok_or_else(|| VoiceError::Model(format!("{}: not a UTF-8 path", model.display())))?;
    WhisperContext::new_with_params(path, p)
        .map_err(|e| VoiceError::Model(format!("cannot load {}: {e}", model.display())))
}

impl Transcriber for Whisper {
    fn transcribe(&self, model: &Path, req: &Request) -> Result<Transcript, VoiceError> {
        if req.pcm.samples.is_empty() {
            return Err(VoiceError::Empty);
        }
        let mut guard = self.ctx.lock().expect("whisper ctx");
        if guard.as_ref().is_none_or(|(p, _)| p != model) {
            *guard = None;
            let started = std::time::Instant::now();
            *guard = Some((model.to_path_buf(), load(model)?));
            tracing::info!(
                model = %model.display(),
                ms = started.elapsed().as_millis() as u64,
                "stt: model loaded"
            );
        }
        let (_, ctx) = guard.as_ref().expect("loaded");
        let eng = |e: whisper_rs::WhisperError| VoiceError::Engine(e.to_string());
        let mut state = ctx.create_state().map_err(eng)?;
        let n = threads();

        let lang = match req.language.code() {
            Some(c) => c,
            None => detect(&mut state, &req.pcm.samples, n)?,
        };
        if req.pcm.rms() < SILENCE_RMS {
            return Ok(Transcript {
                text: String::new(),
                language: lang.into(),
            });
        }

        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_language(Some(lang));
        p.set_n_threads(n as i32);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_special(false);
        p.set_print_timestamps(false);
        p.set_suppress_blank(true);
        p.set_no_context(true);
        if let Some(pr) = req.prompt.as_deref().filter(|s| !s.trim().is_empty()) {
            p.set_initial_prompt(pr);
        }
        state.full(p, &req.pcm.samples).map_err(eng)?;
        let mut raw = String::new();
        for seg in state.as_iter() {
            raw.push_str(&seg.to_string());
        }
        Ok(Transcript {
            text: clean_text(&raw),
            language: lang.into(),
        })
    }

    fn loaded(&self) -> bool {
        self.ctx.lock().expect("whisper ctx").is_some()
    }

    fn unload(&self) {
        *self.ctx.lock().expect("whisper ctx") = None;
    }
}

/// Russian or English, whichever whisper.cpp finds more likely in the first 30 s.
fn detect(
    state: &mut whisper_rs::WhisperState,
    samples: &[f32],
    n: usize,
) -> Result<&'static str, VoiceError> {
    let eng = |e: whisper_rs::WhisperError| VoiceError::Engine(e.to_string());
    state.pcm_to_mel(samples, n).map_err(eng)?;
    let (_, probs) = state.lang_detect(0, n).map_err(eng)?;
    let p = |code: &str| {
        whisper_rs::get_lang_id(code)
            .and_then(|i| probs.get(i as usize).copied())
            .unwrap_or(0.0)
    };
    Ok(if p("en") > p("ru") { "en" } else { "ru" })
}

/// Language codes the engine can be asked for.
pub fn supported(l: Language) -> bool {
    l.code()
        .is_none_or(|c| whisper_rs::get_lang_id(c).is_some())
}

#[cfg(test)]
mod tests {
    //! Real-model tests: set `LH_TEST_WHISPER_MODEL=/path/to/ggml-small.bin` (macOS `say`
    //! makes the speech). Skipped otherwise, as in CI.
    use super::*;
    use crate::audio;

    fn model() -> Option<PathBuf> {
        std::env::var_os("LH_TEST_WHISPER_MODEL").map(PathBuf::from)
    }

    fn say(voice: &str, text: &str) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("s.wav");
        let st = std::process::Command::new("say")
            .args(["-v", voice, "-o"])
            .arg(&out)
            .args(["--file-format=WAVE", "--data-format=LEI16@16000", text])
            .status()
            .unwrap();
        assert!(st.success());
        std::fs::read(out).unwrap()
    }

    #[test]
    fn transcribes_russian_with_date_and_detects_language() {
        let Some(m) = model() else {
            eprintln!("skipped: LH_TEST_WHISPER_MODEL not set");
            return;
        };
        let w = Whisper::new();
        let wav = say(
            "Milena",
            "Позвонить Ивану Петрову послезавтра в десять утра",
        );
        let pcm = audio::decode(&wav, Some("audio/wav"), 60_000).unwrap();
        let t = w
            .transcribe(
                &m,
                &Request {
                    pcm: &pcm,
                    language: Language::Auto,
                    prompt: Some("Little Helper, OpenSpec, Иван Петров.".into()),
                },
            )
            .unwrap();
        assert_eq!(t.language, "ru");
        let low = t.text.to_lowercase();
        assert!(low.contains("послезавтра"), "{}", t.text);
        assert!(low.contains("иван"), "{}", t.text);
        assert!(w.loaded());
        w.unload();
        assert!(!w.loaded());
    }

    #[test]
    fn detects_english() {
        let Some(m) = model() else {
            return;
        };
        let w = Whisper::new();
        let wav = say("Samantha", "Remind me to send the report tomorrow morning");
        let pcm = audio::decode(&wav, Some("audio/wav"), 60_000).unwrap();
        let t = w
            .transcribe(
                &m,
                &Request {
                    pcm: &pcm,
                    language: Language::Auto,
                    prompt: None,
                },
            )
            .unwrap();
        assert_eq!(t.language, "en", "{}", t.text);
        assert!(t.text.to_lowercase().contains("report"), "{}", t.text);
    }

    #[test]
    fn silence_gives_empty_text() {
        let Some(m) = model() else {
            return;
        };
        let w = Whisper::new();
        let pcm = audio::Pcm {
            samples: vec![0.0; 16_000 * 2],
        };
        let t = w
            .transcribe(
                &m,
                &Request {
                    pcm: &pcm,
                    language: Language::Ru,
                    prompt: None,
                },
            )
            .unwrap();
        assert_eq!(t.text, "");
    }
}
