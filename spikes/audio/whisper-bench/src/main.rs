//! A0 spike: transcribe a directory of 16 kHz mono WAV files with whisper.cpp
//! (via whisper-rs, Metal) and print one JSON line per file.
//!
//! Usage: whisper-bench <model.bin> <wav-dir> [--prompt "<initial prompt>"] [--cpu] [--flash]
//!
//! Peak RAM is measured from outside (`/usr/bin/time -l`), so the spike needs no
//! `unsafe` and no libc calls.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::json;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

fn read_wav(path: &PathBuf) -> Vec<f32> {
    let mut reader = hound::WavReader::open(path).expect("open wav");
    let spec = reader.spec();
    assert_eq!(spec.sample_rate, 16_000, "{path:?}: need 16 kHz");
    assert_eq!(spec.channels, 1, "{path:?}: need mono");
    reader
        .samples::<i16>()
        .map(|s| s.expect("sample") as f32 / 32768.0)
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let model = &args[1];
    let dir = PathBuf::from(&args[2]);
    let prompt = args
        .iter()
        .position(|a| a == "--prompt")
        .map(|i| args[i + 1].clone());
    let use_gpu = !args.iter().any(|a| a == "--cpu");
    let flash = args.iter().any(|a| a == "--flash");

    let t_load = Instant::now();
    let mut cparams = WhisperContextParameters::default();
    cparams.use_gpu(use_gpu);
    cparams.flash_attn(flash);
    let ctx = WhisperContext::new_with_params(model, cparams).expect("load model");
    let mut state = ctx.create_state().expect("state");
    let load_ms = t_load.elapsed().as_millis();
    eprintln!("loaded {model} in {load_ms} ms (gpu={use_gpu}, flash_attn={flash})");

    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("read dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "wav"))
        .collect();
    files.sort();

    // Warm-up run (first Metal run compiles kernels); not counted.
    if let Some(first) = files.first() {
        let samples = read_wav(first);
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_language(Some("ru"));
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_timestamps(false);
        state.full(p, &samples).expect("warmup");
    }

    for path in &files {
        let samples = read_wav(path);
        let audio_ms = samples.len() as u128 * 1000 / 16_000;
        let first_seg: Arc<Mutex<Option<u128>>> = Arc::new(Mutex::new(None));

        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_language(Some("ru"));
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_timestamps(false);
        p.set_n_threads(4);
        if let Some(pr) = &prompt {
            p.set_initial_prompt(pr);
        }
        let start = Instant::now();
        let fs = first_seg.clone();
        p.set_segment_callback_safe(move |_seg: whisper_rs::SegmentCallbackData| {
            let mut g = fs.lock().expect("lock");
            if g.is_none() {
                *g = Some(start.elapsed().as_millis());
            }
        });
        state.full(p, &samples).expect("transcribe");
        let total_ms = start.elapsed().as_millis();

        let mut text = String::new();
        for seg in state.as_iter() {
            text.push_str(&seg.to_string());
        }
        let first_ms = first_seg.lock().expect("lock").unwrap_or(total_ms);
        println!(
            "{}",
            json!({
                "file": path.file_name().unwrap().to_string_lossy(),
                "text": text.trim(),
                "audio_ms": audio_ms,
                "first_ms": first_ms,
                "total_ms": total_ms,
                "load_ms": load_ms,
            })
        );
    }
}
