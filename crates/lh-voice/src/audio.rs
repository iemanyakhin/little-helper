//! Audio decoding to what Whisper wants: 16 kHz mono `f32` in `[-1, 1]`.
//!
//! Containers: WAV, Ogg, WebM/Matroska, MP4/M4A, CAF, AIFF. Codecs: PCM, ADPCM, FLAC, Vorbis,
//! AAC (symphonia) and Opus (`symphonia-opus`, pure Rust). That covers MediaRecorder in WebKit
//! (`audio/mp4` AAC, `audio/webm` Opus), Chromium (`audio/webm` Opus), Telegram voice notes
//! (Ogg/Opus) and `say -o x.wav`.

use std::io::Cursor;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

use crate::VoiceError;

/// The sample rate Whisper works at.
pub const SAMPLE_RATE: u32 = 16_000;

/// Decoded audio, 16 kHz mono.
#[derive(Debug, Clone)]
pub struct Pcm {
    pub samples: Vec<f32>,
}

impl Pcm {
    pub fn duration_ms(&self) -> u64 {
        self.samples.len() as u64 * 1000 / SAMPLE_RATE as u64
    }

    /// Root mean square level (0 for silence), for "nothing was said" checks.
    pub fn rms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let s: f64 = self.samples.iter().map(|x| (*x as f64) * (*x as f64)).sum();
        (s / self.samples.len() as f64).sqrt() as f32
    }
}

/// Container hint from a MIME type such as `audio/webm;codecs=opus` (parameters ignored).
pub fn extension_for(mime: &str) -> Option<&'static str> {
    let base = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    Some(match base.as_str() {
        "audio/wav" | "audio/wave" | "audio/x-wav" | "audio/vnd.wave" => "wav",
        "audio/webm" | "video/webm" => "webm",
        "audio/ogg" | "audio/opus" | "application/ogg" => "ogg",
        "audio/mp4" | "audio/m4a" | "audio/x-m4a" | "audio/aac" | "video/mp4" => "m4a",
        "audio/x-caf" => "caf",
        "audio/aiff" | "audio/x-aiff" => "aiff",
        "audio/flac" | "audio/x-flac" => "flac",
        _ => return None,
    })
}

fn codecs() -> CodecRegistry {
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder_at_tier::<symphonia_opus::OpusDecoder>(Tier::Fallback);
    codecs
}

/// Decode `bytes` (any supported container) to 16 kHz mono. `mime` is a hint; the content is
/// probed either way. Audio longer than `max_ms` is refused.
pub fn decode(bytes: &[u8], mime: Option<&str>, max_ms: u64) -> Result<Pcm, VoiceError> {
    if bytes.is_empty() {
        return Err(VoiceError::Empty);
    }
    let mut hint = Hint::new();
    if let Some(m) = mime {
        if let Some(ext) = extension_for(m) {
            hint.with_extension(ext);
        }
        hint.mime_type(m.split(';').next().unwrap_or(m).trim());
    }
    let mss = MediaSourceStream::new(
        Box::new(Cursor::new(bytes.to_vec())),
        MediaSourceStreamOptions::default(),
    );
    let bad = |e: SymError| VoiceError::Format(e.to_string());
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(bad)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| VoiceError::Format("no audio track".into()))?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| VoiceError::Format("the track has no audio parameters".into()))?
        .clone();
    let mut decoder = codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(bad)?;

    let mut mono: Vec<f32> = Vec::new();
    let mut rate: u32 = 0;
    let mut buf: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            // Truncated uploads (recording cut off) end with an I/O error: keep what we have.
            Err(SymError::IoError(_)) => break,
            Err(e) => return Err(bad(e)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // A damaged packet: skip it, as players do.
            Err(SymError::DecodeError(e)) => {
                tracing::debug!("stt: skipped a damaged packet: {e}");
                continue;
            }
            Err(e) => return Err(bad(e)),
        };
        let spec = decoded.spec().clone();
        let ch = spec.channels().count().max(1);
        if rate == 0 {
            rate = spec.rate();
        }
        decoded.copy_to_vec_interleaved(&mut buf);
        mono.extend(
            buf.chunks(ch)
                .map(|frame| frame.iter().sum::<f32>() / ch as f32),
        );
        if rate > 0 && mono.len() as u64 * 1000 / rate as u64 > max_ms {
            return Err(VoiceError::TooLong { max_ms });
        }
    }
    if mono.is_empty() || rate == 0 {
        return Err(VoiceError::Empty);
    }
    Ok(Pcm {
        samples: resample(&mono, rate, SAMPLE_RATE),
    })
}

/// Resample mono audio: a box low-pass when going down, then linear interpolation. Good
/// enough for speech recognition (Whisper's own front end low-passes at 8 kHz anyway).
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let filtered: Vec<f32> = if ratio > 1.0 {
        let w = ratio.round().max(1.0) as usize;
        if w <= 1 {
            input.to_vec()
        } else {
            // moving average over `w` input samples, centred
            let mut out = Vec::with_capacity(input.len());
            let mut acc = 0.0f64;
            let half = w / 2;
            let n = input.len();
            let mut prefix = Vec::with_capacity(n + 1);
            prefix.push(0.0f64);
            for x in input {
                acc += *x as f64;
                prefix.push(acc);
            }
            for i in 0..n {
                let lo = i.saturating_sub(half);
                let hi = (i + w - half).min(n);
                out.push(((prefix[hi] - prefix[lo]) / (hi - lo) as f64) as f32);
            }
            out
        }
    } else {
        input.to_vec()
    };
    let out_len = ((input.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let j = pos.floor() as usize;
        let frac = (pos - j as f64) as f32;
        let a = filtered[j.min(filtered.len() - 1)];
        let b = filtered[(j + 1).min(filtered.len() - 1)];
        out.push(a + (b - a) * frac);
    }
    out
}

/// A 16-bit PCM WAV file (tests and fixtures).
pub fn wav_bytes(samples: &[f32], rate: u32, channels: u16) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&channels.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    v.extend_from_slice(&(channels * 2).to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let i = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        v.extend_from_slice(&i.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, secs: f32, hz: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize)
            .map(|i| (i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin() * 0.5)
            .collect()
    }

    #[test]
    fn wav_16k_mono_decodes_unchanged_length() {
        let s = tone(16_000, 1.0, 440.0);
        let pcm = decode(&wav_bytes(&s, 16_000, 1), Some("audio/wav"), 60_000).unwrap();
        assert_eq!(pcm.samples.len(), 16_000);
        assert_eq!(pcm.duration_ms(), 1000);
        assert!((pcm.rms() - 0.353).abs() < 0.01, "rms {}", pcm.rms());
    }

    #[test]
    fn wav_48k_stereo_is_downmixed_and_resampled() {
        let mono = tone(48_000, 0.5, 300.0);
        let stereo: Vec<f32> = mono.iter().flat_map(|x| [*x, *x]).collect();
        let pcm = decode(&wav_bytes(&stereo, 48_000, 2), None, 60_000).unwrap();
        assert_eq!(pcm.samples.len(), 8_000);
        assert!(pcm.rms() > 0.3);
    }

    #[test]
    fn mime_with_parameters_maps_to_container() {
        assert_eq!(extension_for("audio/webm;codecs=opus"), Some("webm"));
        assert_eq!(extension_for("audio/ogg; codecs=opus"), Some("ogg"));
        assert_eq!(extension_for("audio/mp4"), Some("m4a"));
        assert_eq!(extension_for("text/plain"), None);
    }

    #[test]
    fn garbage_and_empty_are_errors() {
        assert!(matches!(decode(b"", None, 1000), Err(VoiceError::Empty)));
        assert!(matches!(
            decode(b"definitely not audio at all", Some("audio/wav"), 1000),
            Err(VoiceError::Format(_))
        ));
    }

    #[test]
    fn too_long_audio_is_refused() {
        let s = tone(16_000, 3.0, 440.0);
        assert!(matches!(
            decode(&wav_bytes(&s, 16_000, 1), None, 1000),
            Err(VoiceError::TooLong { .. })
        ));
    }

    /// Fixtures made from `say -v Milena` with ffmpeg (see tests/fixtures/README.md).
    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!(
            "{}/tests/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn ogg_opus_webm_opus_and_m4a_aac_decode() {
        for (f, mime) in [
            ("privet.ogg", "audio/ogg;codecs=opus"),
            ("privet.webm", "audio/webm;codecs=opus"),
            ("privet.m4a", "audio/mp4"),
            ("privet.wav", "audio/wav"),
        ] {
            let pcm =
                decode(&fixture(f), Some(mime), 60_000).unwrap_or_else(|e| panic!("{f}: {e}"));
            let ms = pcm.duration_ms();
            assert!((400..2500).contains(&ms), "{f}: {ms} ms");
            assert!(pcm.rms() > 0.01, "{f}: silent ({})", pcm.rms());
        }
    }
}
