//! A simple energy voice-activity detector (change simplify-voice-ux).
//!
//! Two uses:
//! - [`Endpointer`]: live end-of-speech detection while recording — the app stops a hands-free
//!   recording after [`EndpointConfig::silence_ms`] of quiet that follows speech, or after
//!   [`EndpointConfig::no_speech_ms`] when nobody speaks at all. The desktop app runs the same
//!   rules in TypeScript (`apps/desktop/ui/src/lib/vad.ts`, same constants) because the level
//!   meter lives in the webview; this is the reference implementation and its tests.
//! - [`trim`]: the daemon cuts leading and trailing silence before Whisper (less to decode,
//!   fewer invented words on quiet tails), keeping a short margin around the speech.
//!
//! Speech is a frame whose RMS is above both an absolute floor and a multiple of the noise
//! floor, which follows the quietest recent frames — enough for a laptop microphone in a room.
//! No model, no allocation per frame.

use crate::audio::{Pcm, SAMPLE_RATE};

/// Frame length of the detector, milliseconds.
pub const FRAME_MS: u32 = 30;
/// A frame is speech when its RMS is above this (full scale 1.0)…
pub const MIN_SPEECH_RMS: f32 = 0.012;
/// …and above this multiple of the noise floor.
pub const NOISE_FACTOR: f32 = 2.5;
/// The first frames only measure the room (the noise floor); they are never speech.
pub const CALIBRATION_FRAMES: u32 = 3;
/// Margin kept around the speech by [`trim`], milliseconds.
pub const TRIM_MARGIN_MS: u32 = 250;

/// Rules of the live endpointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndpointConfig {
    /// Quiet after speech that ends the recording.
    pub silence_ms: u32,
    /// Stop when no speech at all came in this long.
    pub no_speech_ms: u32,
    /// Speech must last this long (in total) before silence may end the recording — a click
    /// or a cough does not count as having spoken.
    pub min_speech_ms: u32,
    /// Hard limit of one recording.
    pub max_ms: u32,
}

impl Default for EndpointConfig {
    fn default() -> Self {
        EndpointConfig {
            silence_ms: 1_500,
            no_speech_ms: 8_000,
            min_speech_ms: 240,
            max_ms: 300_000,
        }
    }
}

/// What the endpointer says after a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endpoint {
    /// Keep recording.
    Continue,
    /// Speech was followed by enough quiet: stop and recognize.
    Silence,
    /// Nobody spoke: stop and say so.
    NoSpeech,
    /// The recording reached its limit.
    MaxLength,
}

/// Noise floor that follows the quiet: falls fast to a quieter frame, rises slowly.
#[derive(Debug, Clone, Copy)]
struct Floor(Option<f32>);

impl Floor {
    fn update(&mut self, rms: f32) -> f32 {
        let f = match self.0 {
            None => rms,
            Some(f) if rms < f => f * 0.5 + rms * 0.5,
            Some(f) => f * 0.995 + rms * 0.005,
        };
        self.0 = Some(f);
        f
    }
}

/// Is a frame with this RMS speech, given the noise floor before it?
pub fn is_speech(rms: f32, floor: f32) -> bool {
    rms >= MIN_SPEECH_RMS && rms >= floor * NOISE_FACTOR
}

/// Live end-of-speech detection over frame levels.
#[derive(Debug, Clone)]
pub struct Endpointer {
    cfg: EndpointConfig,
    floor: Floor,
    frames: u32,
    elapsed: u32,
    speech: u32,
    quiet: u32,
}

impl Endpointer {
    pub fn new(cfg: EndpointConfig) -> Endpointer {
        Endpointer {
            cfg,
            floor: Floor(None),
            frames: 0,
            elapsed: 0,
            speech: 0,
            quiet: 0,
        }
    }

    /// Whether enough speech came to count as having spoken.
    pub fn heard(&self) -> bool {
        self.speech >= self.cfg.min_speech_ms
    }

    /// Feed one frame: its RMS and length.
    pub fn push(&mut self, rms: f32, ms: u32) -> Endpoint {
        self.frames += 1;
        let speech = if self.frames <= CALIBRATION_FRAMES {
            // the quietest of the first frames is the room
            self.floor.0 = Some(self.floor.0.map_or(rms, |f| f.min(rms)));
            false
        } else {
            // judged against the floor before this frame: a loud frame does not raise its bar
            let speech = is_speech(rms, self.floor.0.unwrap_or(0.0));
            if !speech {
                self.floor.update(rms);
            }
            speech
        };
        self.elapsed += ms;
        if speech {
            self.speech += ms;
            self.quiet = 0;
        } else {
            self.quiet += ms;
        }
        if self.elapsed >= self.cfg.max_ms {
            Endpoint::MaxLength
        } else if self.heard() && self.quiet >= self.cfg.silence_ms {
            Endpoint::Silence
        } else if !self.heard() && self.elapsed >= self.cfg.no_speech_ms {
            Endpoint::NoSpeech
        } else {
            Endpoint::Continue
        }
    }
}

/// RMS of each [`FRAME_MS`] frame of 16 kHz samples (the last partial frame included).
pub fn frame_levels(samples: &[f32]) -> Vec<f32> {
    let n = (SAMPLE_RATE * FRAME_MS / 1000) as usize;
    samples
        .chunks(n)
        .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
        .collect()
}

/// First and last sample of speech (with [`TRIM_MARGIN_MS`] around it), or `None` when the
/// recording holds no speech.
pub fn speech_bounds(samples: &[f32]) -> Option<(usize, usize)> {
    let n = (SAMPLE_RATE * FRAME_MS / 1000) as usize;
    let levels = frame_levels(samples);
    // the floor of a whole recording: its quietest tenth, capped so that a recording that is
    // all speech keeps all of it (trimming must never cut words)
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted
        .get(sorted.len() / 10)
        .copied()
        .unwrap_or(0.0)
        .min(MIN_SPEECH_RMS);
    let first = levels.iter().position(|&l| is_speech(l, floor))?;
    let last = levels.iter().rposition(|&l| is_speech(l, floor))?;
    let margin = (SAMPLE_RATE * TRIM_MARGIN_MS / 1000) as usize;
    let start = (first * n).saturating_sub(margin);
    let end = ((last + 1) * n + margin).min(samples.len());
    Some((start, end))
}

/// The recording without its leading and trailing silence; empty when it holds no speech.
pub fn trim(pcm: &Pcm) -> Pcm {
    match speech_bounds(&pcm.samples) {
        Some((a, b)) => Pcm {
            samples: pcm.samples[a..b].to_vec(),
        },
        None => Pcm { samples: vec![] },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: u32, amp: f32) -> Vec<f32> {
        let n = (SAMPLE_RATE * ms / 1000) as usize;
        (0..n)
            .map(|i| (i as f32 / SAMPLE_RATE as f32 * 220.0 * std::f32::consts::TAU).sin() * amp)
            .collect()
    }

    /// Room noise: a deterministic pseudo-random hiss at `amp`.
    fn hiss(ms: u32, amp: f32) -> Vec<f32> {
        let n = (SAMPLE_RATE * ms / 1000) as usize;
        let mut x: u32 = 12345;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                ((x >> 16) as f32 / 32768.0 - 1.0) * amp
            })
            .collect()
    }

    fn feed(e: &mut Endpointer, samples: &[f32]) -> (Endpoint, u32) {
        let mut t = 0;
        for l in frame_levels(samples) {
            t += FRAME_MS;
            let r = e.push(l, FRAME_MS);
            if r != Endpoint::Continue {
                return (r, t);
            }
        }
        (Endpoint::Continue, t)
    }

    /// simplify-voice-ux "Hands-free recording stops after the speech".
    #[test]
    fn stops_after_silence_that_follows_speech() {
        let mut e = Endpointer::new(EndpointConfig::default());
        let mut s = hiss(600, 0.004);
        s.extend(tone(1_200, 0.2));
        s.extend(hiss(5_000, 0.004));
        let (r, t) = feed(&mut e, &s);
        assert_eq!(r, Endpoint::Silence);
        // 600 ms noise + 1200 ms speech + 1500 ms quiet (one frame of rounding)
        assert!((3_270..=3_360).contains(&t), "stopped at {t} ms");
    }

    #[test]
    fn short_pauses_inside_speech_do_not_stop() {
        let mut e = Endpointer::new(EndpointConfig::default());
        let mut s = tone(800, 0.2);
        s.extend(hiss(900, 0.004));
        s.extend(tone(800, 0.2));
        assert_eq!(feed(&mut e, &s).0, Endpoint::Continue);
    }

    #[test]
    fn no_speech_and_clicks_end_as_no_speech() {
        let mut e = Endpointer::new(EndpointConfig::default());
        let mut s = hiss(2_000, 0.004);
        s.extend(tone(60, 0.3)); // a click: too short to count
        s.extend(hiss(7_000, 0.004));
        let (r, t) = feed(&mut e, &s);
        assert_eq!(r, Endpoint::NoSpeech);
        assert!((8_000..=8_040).contains(&t), "{t}");
        assert!(!e.heard());
    }

    #[test]
    fn loud_room_raises_the_bar() {
        // steady fan noise at 0.03 is above the absolute floor but is not speech
        let mut e = Endpointer::new(EndpointConfig {
            no_speech_ms: 3_000,
            ..EndpointConfig::default()
        });
        assert_eq!(feed(&mut e, &hiss(4_000, 0.05)).0, Endpoint::NoSpeech);
        let mut e = Endpointer::new(EndpointConfig::default());
        let mut s = hiss(1_000, 0.05);
        s.extend(tone(1_000, 0.4));
        s.extend(hiss(2_000, 0.05));
        assert_eq!(feed(&mut e, &s).0, Endpoint::Silence);
    }

    #[test]
    fn max_length_wins() {
        let mut e = Endpointer::new(EndpointConfig {
            max_ms: 900,
            ..EndpointConfig::default()
        });
        assert_eq!(feed(&mut e, &tone(2_000, 0.2)).0, Endpoint::MaxLength);
    }

    /// simplify-voice-ux "Silence around speech is trimmed before recognition".
    #[test]
    fn trim_keeps_speech_with_a_margin() {
        let mut s = hiss(2_000, 0.003);
        s.extend(tone(1_000, 0.2));
        s.extend(hiss(3_000, 0.003));
        let t = trim(&Pcm { samples: s });
        let ms = t.samples.len() as u32 * 1000 / SAMPLE_RATE;
        assert!((1_450..=1_600).contains(&ms), "kept {ms} ms");
        assert!(
            trim(&Pcm {
                samples: hiss(2_000, 0.003)
            })
            .samples
            .is_empty()
        );
        assert!(trim(&Pcm { samples: vec![] }).samples.is_empty());
        // speech only: nothing to cut
        let only = tone(1_000, 0.2);
        assert_eq!(
            trim(&Pcm {
                samples: only.clone()
            })
            .samples
            .len(),
            only.len()
        );
    }
}
