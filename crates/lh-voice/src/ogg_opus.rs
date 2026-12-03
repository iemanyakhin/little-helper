//! 16 kHz mono samples → an Ogg/Opus file (RFC 7845), the format of Telegram voice notes
//! (change add-telegram-voice). libopus does the encoding through the `opus` crate (its FFI
//! stays inside that crate; ADR 0008), the `ogg` crate writes the pages. Everything happens in
//! memory.

use std::borrow::Cow;

use ogg::writing::{PacketWriteEndInfo, PacketWriter};
use opus::{Application, Bitrate, Channels, Encoder};

use crate::{Pcm, SAMPLE_RATE, VoiceError};

/// 20 ms frames.
const FRAME: usize = SAMPLE_RATE as usize / 50;
/// Granule positions of Ogg/Opus count 48 kHz samples whatever the input rate.
const GRANULE_PER_SAMPLE: u64 = 48_000 / SAMPLE_RATE as u64;
/// Enough for speech; a minute is ~180 KB.
const BITRATE: i32 = 24_000;
/// Largest Opus packet we accept from the encoder.
const MAX_PACKET: usize = 4000;
/// Stream serial number (any value; one stream per file).
const SERIAL: u32 = 0x4c48_5643;

fn err(e: impl std::fmt::Display) -> VoiceError {
    VoiceError::Engine(format!("Opus encoder: {e}"))
}

/// The `OpusHead` identification header.
fn head(pre_skip: u16) -> Vec<u8> {
    let mut h = Vec::with_capacity(19);
    h.extend_from_slice(b"OpusHead");
    h.push(1); // version
    h.push(1); // channels
    h.extend_from_slice(&pre_skip.to_le_bytes());
    h.extend_from_slice(&SAMPLE_RATE.to_le_bytes()); // original input rate (informational)
    h.extend_from_slice(&0i16.to_le_bytes()); // output gain
    h.push(0); // channel mapping family: mono/stereo
    h
}

/// The `OpusTags` comment header.
fn tags() -> Vec<u8> {
    let vendor = b"Little Helper";
    let mut t = Vec::with_capacity(8 + 4 + vendor.len() + 4);
    t.extend_from_slice(b"OpusTags");
    t.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    t.extend_from_slice(vendor);
    t.extend_from_slice(&0u32.to_le_bytes()); // no user comments
    t
}

/// Encode `pcm` (16 kHz mono) as Ogg/Opus.
pub fn encode(pcm: &Pcm) -> Result<Vec<u8>, VoiceError> {
    if pcm.samples.is_empty() {
        return Err(VoiceError::Empty);
    }
    let mut enc = Encoder::new(SAMPLE_RATE, Channels::Mono, Application::Voip).map_err(err)?;
    enc.set_bitrate(Bitrate::Bits(BITRATE)).map_err(err)?;
    let lookahead = enc.get_lookahead().map_err(err)?.max(0) as u64;
    let pre_skip = (lookahead * GRANULE_PER_SAMPLE) as u16;

    let mut w = PacketWriter::new(Vec::new());
    w.write_packet(
        Cow::from(head(pre_skip)),
        SERIAL,
        PacketWriteEndInfo::EndPage,
        0,
    )
    .map_err(err)?;
    w.write_packet(Cow::from(tags()), SERIAL, PacketWriteEndInfo::EndPage, 0)
        .map_err(err)?;

    // the encoder's lookahead delays the signal: pad the end so the last samples come out
    let total = pcm.samples.len();
    let padded = total + lookahead as usize;
    let frames = padded.div_ceil(FRAME);
    let mut frame = vec![0f32; FRAME];
    for i in 0..frames {
        let start = i * FRAME;
        for (k, s) in frame.iter_mut().enumerate() {
            *s = pcm
                .samples
                .get(start + k)
                .copied()
                .unwrap_or(0.0)
                .clamp(-1.0, 1.0);
        }
        let packet = enc.encode_vec_float(&frame, MAX_PACKET).map_err(err)?;
        let last = i + 1 == frames;
        // the last page's granule position trims the padding (RFC 7845 §4)
        let granule = if last {
            (total as u64 + lookahead) * GRANULE_PER_SAMPLE
        } else {
            ((i + 1) * FRAME) as u64 * GRANULE_PER_SAMPLE
        };
        let info = if last {
            PacketWriteEndInfo::EndStream
        } else {
            PacketWriteEndInfo::NormalPacket
        };
        w.write_packet(Cow::from(packet), SERIAL, info, granule)
            .map_err(err)?;
    }
    Ok(w.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(secs: f32) -> Pcm {
        let n = (SAMPLE_RATE as f32 * secs) as usize;
        Pcm {
            samples: (0..n)
                .map(|i| {
                    (i as f32 / SAMPLE_RATE as f32 * 330.0 * std::f32::consts::TAU).sin() * 0.4
                })
                .collect(),
        }
    }

    #[test]
    fn round_trip_through_the_decoder() {
        let pcm = tone(1.5);
        let ogg = encode(&pcm).unwrap();
        assert!(ogg.starts_with(b"OggS"), "an Ogg file");
        assert!(ogg.windows(8).any(|w| w == b"OpusHead"));
        // ~24 kbit/s: 1.5 s is a few KB, far less than the 48 KB of 16-bit PCM
        assert!(ogg.len() < 12_000, "{} bytes", ogg.len());
        let back = crate::audio::decode(&ogg, Some("audio/ogg"), 60_000).unwrap();
        let d = back.duration_ms() as i64;
        assert!((d - 1500).abs() <= 40, "decoded {d} ms");
        assert!(back.rms() > 0.1, "the tone survived: rms {}", back.rms());
    }

    #[test]
    fn empty_is_refused() {
        assert!(matches!(
            encode(&Pcm { samples: vec![] }),
            Err(VoiceError::Empty)
        ));
    }
}
