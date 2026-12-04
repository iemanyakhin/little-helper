//! Speech output through the system's voices (change add-tts; ADR 0009 §4, ADR 0008).
//!
//! macOS speaks with `say` (rendered to a WAV file, played with `afplay`); Linux with
//! `espeak-ng` or Piper when one is installed, played with `paplay`, `pw-play` or `aplay`. Every
//! engine runs as a helper process, so no `unsafe` code is needed. The text goes to the helper on
//! stdin, never on the command line or to disk. Command lines and output parsers are pure
//! functions taking the OS and what is installed, so both OS paths are testable anywhere.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::paths::Os;

/// Speech rate when the settings name none, words per minute (`say`'s default is ~175-200).
pub const DEFAULT_RATE: u32 = 180;
/// Slowest and fastest rate the settings accept, words per minute.
pub const MIN_RATE: u32 = 80;
pub const MAX_RATE: u32 = 400;

/// One installed voice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    /// What the engine takes as the voice argument (`say -v <id>`, `espeak-ng -v <id>`, the
    /// Piper model path).
    pub id: String,
    /// Name to show.
    pub name: String,
    /// Language code, `ru`, `en`, … (from `ru_RU`, `en-GB`, …).
    pub lang: String,
    /// Full locale as the engine reports it (`ru_RU`, `en-gb`).
    pub locale: String,
}

/// The synthesizer a machine has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Synth {
    /// macOS `say`.
    Say(PathBuf),
    /// `espeak-ng`.
    EspeakNg(PathBuf),
    /// Piper with an `.onnx` voice model.
    Piper { program: PathBuf, model: PathBuf },
}

impl Synth {
    /// Short name for status lines: `say`, `espeak-ng`, `piper`.
    pub fn name(&self) -> &'static str {
        match self {
            Synth::Say(_) => "say",
            Synth::EspeakNg(_) => "espeak-ng",
            Synth::Piper { .. } => "piper",
        }
    }
}

/// A synthesizer and a player: everything needed to speak.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemSpeech {
    pub synth: Synth,
    /// Program that plays a WAV file given as its last argument, with fixed leading arguments.
    pub player: (PathBuf, Vec<String>),
}

/// Why nothing can speak on this machine (shown to the user as is).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NoVoice(pub String);

/// Message when Linux has no synthesizer.
pub const NO_VOICE_LINUX: &str = "нет голоса: установите espeak-ng (например, `sudo apt install espeak-ng`) или Piper с голосом и укажите speech.piper_model";
/// Message when Linux has a synthesizer but nothing that plays sound.
pub const NO_PLAYER_LINUX: &str =
    "нет голоса: не найден проигрыватель звука (paplay, pw-play или aplay)";
/// Message when macOS lacks `say` or `afplay` (should not happen).
pub const NO_VOICE_MACOS: &str = "нет голоса: не найдены системные программы say и afplay";

/// Pick the synthesizer and player for `os`, given how to find a program and the configured
/// Piper model. On Linux espeak-ng wins over Piper unless a Piper model is configured.
pub fn probe_with(
    os: Os,
    find: impl Fn(&str) -> Option<PathBuf>,
    piper_model: Option<&Path>,
) -> Result<SystemSpeech, NoVoice> {
    match os {
        Os::Macos => match (find("say"), find("afplay")) {
            (Some(say), Some(afplay)) => Ok(SystemSpeech {
                synth: Synth::Say(say),
                player: (afplay, vec![]),
            }),
            _ => Err(NoVoice(NO_VOICE_MACOS.into())),
        },
        Os::Linux => {
            let piper = piper_model
                .filter(|m| m.is_file())
                .and_then(|m| find("piper").map(|p| (p, m.to_path_buf())));
            let synth = match (piper, find("espeak-ng")) {
                (Some((program, model)), _) => Synth::Piper { program, model },
                (None, Some(e)) => Synth::EspeakNg(e),
                (None, None) => return Err(NoVoice(NO_VOICE_LINUX.into())),
            };
            let player = player_with(os, &find)?;
            Ok(SystemSpeech { synth, player })
        }
    }
}

/// The program that plays a WAV file (with its fixed leading arguments) on `os`, whatever
/// synthesizer rendered it (the system voices or the downloaded Piper voices).
pub fn player_with(
    os: Os,
    find: impl Fn(&str) -> Option<PathBuf>,
) -> Result<(PathBuf, Vec<String>), NoVoice> {
    match os {
        Os::Macos => find("afplay")
            .map(|p| (p, vec![]))
            .ok_or_else(|| NoVoice(NO_VOICE_MACOS.into())),
        Os::Linux => {
            if let Some(p) = find("paplay") {
                Ok((p, vec![]))
            } else if let Some(p) = find("pw-play") {
                Ok((p, vec![]))
            } else if let Some(p) = find("aplay") {
                Ok((p, vec!["-q".into()]))
            } else {
                Err(NoVoice(NO_PLAYER_LINUX.into()))
            }
        }
    }
}

/// [`player_with`] on this machine.
pub fn player() -> Result<(PathBuf, Vec<String>), NoVoice> {
    player_with(Os::current(), find_program)
}

/// How natural a system voice sounds, best first: macOS names the voices downloaded in
/// «System Settings → Accessibility → Spoken Content» `… (Premium)` and `… (Enhanced)`; the
/// preinstalled ones are compact. Used to pick a voice when the settings name none.
pub fn voice_rank(name: &str) -> u8 {
    if name.contains("(Premium)") {
        0
    } else if name.contains("(Enhanced)") {
        1
    } else {
        2
    }
}

/// [`probe_with`] on this machine: programs on `PATH` plus the usual system folders (a
/// launchd/systemd service often runs with a short `PATH`).
pub fn probe(piper_model: Option<&Path>) -> Result<SystemSpeech, NoVoice> {
    probe_with(Os::current(), find_program, piper_model)
}

/// An executable named `name` on `PATH` or in `/usr/bin`, `/usr/local/bin`, `/opt/homebrew/bin`.
pub fn find_program(name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for d in ["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin", "/bin"] {
        dirs.push(PathBuf::from(d));
    }
    dirs.into_iter()
        .map(|d| d.join(name))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

/// Program and arguments that render the text read from stdin into the WAV file `out` with
/// `voice` (engine default when `None`) at `rate` words per minute.
pub fn render_command(
    synth: &Synth,
    voice: Option<&str>,
    rate: u32,
    out: &Path,
) -> (PathBuf, Vec<String>) {
    let out = out.to_string_lossy().into_owned();
    let rate = rate.clamp(MIN_RATE, MAX_RATE);
    match synth {
        Synth::Say(p) => {
            let mut a = vec![];
            if let Some(v) = voice {
                a.extend(["-v".into(), v.into()]);
            }
            a.extend([
                "-r".into(),
                rate.to_string(),
                "-o".into(),
                out,
                "--file-format=WAVE".into(),
                "--data-format=LEI16@22050".into(),
                "-f".into(),
                "-".into(),
            ]);
            (p.clone(), a)
        }
        Synth::EspeakNg(p) => {
            let mut a = vec![];
            if let Some(v) = voice {
                a.extend(["-v".into(), v.into()]);
            }
            a.extend([
                "-s".into(),
                rate.to_string(),
                "-w".into(),
                out,
                "--stdin".into(),
            ]);
            (p.clone(), a)
        }
        Synth::Piper { program, model } => {
            // Piper's speed is a length scale: 1.0 is its natural pace (about DEFAULT_RATE).
            let scale = f64::from(DEFAULT_RATE) / f64::from(rate);
            let model = voice
                .map(str::to_string)
                .unwrap_or_else(|| model.to_string_lossy().into_owned());
            (
                program.clone(),
                vec![
                    "--model".into(),
                    model,
                    "--length_scale".into(),
                    format!("{scale:.2}"),
                    "--output_file".into(),
                    out,
                ],
            )
        }
    }
}

/// Program and arguments that list the voices of `synth` (`None`: Piper has only its model).
pub fn voices_command(synth: &Synth) -> Option<(PathBuf, Vec<String>)> {
    match synth {
        Synth::Say(p) => Some((p.clone(), vec!["-v".into(), "?".into()])),
        Synth::EspeakNg(p) => Some((p.clone(), vec!["--voices".into()])),
        Synth::Piper { .. } => None,
    }
}

/// The voice of a Piper model: its file name, language from the `ru_RU-…` prefix.
pub fn piper_voice(model: &Path) -> Voice {
    let stem = model
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let locale = stem.split('-').next().unwrap_or("").to_string();
    Voice {
        id: model.to_string_lossy().into_owned(),
        name: stem.clone(),
        lang: lang_of(&locale),
        locale,
    }
}

fn lang_of(locale: &str) -> String {
    locale
        .split(['_', '-'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Parse `say -v '?'`: `Name   ru_RU    # sample`. Names may contain spaces and parentheses
/// (`Eddy (English (UK))`), so the locale is the last word before `#`.
pub fn parse_say_voices(out: &str) -> Vec<Voice> {
    out.lines()
        .filter_map(|line| {
            let head = line.split_once('#').map_or(line, |(h, _)| h).trim_end();
            let (name, locale) = head.rsplit_once(char::is_whitespace)?;
            let name = name.trim();
            if name.is_empty() || !looks_like_locale(locale) {
                return None;
            }
            Some(Voice {
                id: name.to_string(),
                name: name.to_string(),
                lang: lang_of(locale),
                locale: locale.to_string(),
            })
        })
        .collect()
}

fn looks_like_locale(s: &str) -> bool {
    let mut parts = s.split(['_', '-']);
    let lang = parts.next().unwrap_or("");
    (2..=3).contains(&lang.len()) && lang.chars().all(|c| c.is_ascii_alphabetic())
}

/// Parse `espeak-ng --voices`: a header, then `Pty Language Age/Gender VoiceName File Other`.
/// The voice id is the language column (`ru`, `en-gb`), what `-v` takes.
pub fn parse_espeak_voices(out: &str) -> Vec<Voice> {
    out.lines()
        .skip_while(|l| !l.trim_start().starts_with("Pty"))
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 4 || cols[0].parse::<u32>().is_err() {
                return None;
            }
            let locale = cols[1];
            Some(Voice {
                id: locale.to_string(),
                name: cols[3].replace('_', " "),
                lang: lang_of(locale),
                locale: locale.to_string(),
            })
        })
        .collect()
}

/// Russian and English voices only (what the Settings list shows), Russian first, then by name.
pub fn ru_en(mut voices: Vec<Voice>) -> Vec<Voice> {
    voices.retain(|v| v.lang == "ru" || v.lang == "en");
    voices.sort_by(|a, b| (a.lang != "ru", &a.name).cmp(&(b.lang != "ru", &b.name)));
    voices
}

/// Length of a PCM WAV file from its header (`fmt ` byte rate, `data` size); `None` when the
/// bytes are not a WAV file. Chunks before `data` (such as macOS's `FLLR` padding) are skipped.
pub fn wav_duration(bytes: &[u8]) -> Option<Duration> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut i = 12;
    let mut byte_rate = None;
    while i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let size = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().ok()?) as usize;
        let body = i + 8;
        if id == b"fmt " && body + 12 <= bytes.len() {
            byte_rate = Some(u32::from_le_bytes(
                bytes[body + 8..body + 12].try_into().ok()?,
            ));
        }
        if id == b"data" {
            let rate = byte_rate.filter(|r| *r > 0)?;
            // a streamed WAV (Piper, espeak-ng to a pipe) may leave the size at 0 or u32::MAX
            let size = size.min(bytes.len().saturating_sub(body));
            return Some(Duration::from_secs_f64(size as f64 / f64::from(rate)));
        }
        i = body + size + (size & 1);
    }
    None
}

/// Pause a playing helper (SIGSTOP).
pub fn pause(pid: u32) -> std::io::Result<()> {
    signal(pid, true)
}

/// Resume a paused helper (SIGCONT).
pub fn resume(pid: u32) -> std::io::Result<()> {
    signal(pid, false)
}

#[cfg(unix)]
fn signal(pid: u32, stop: bool) -> std::io::Result<()> {
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;
    let pid = i32::try_from(pid).map_err(std::io::Error::other)?;
    let sig = if stop {
        Signal::SIGSTOP
    } else {
        Signal::SIGCONT
    };
    kill(Pid::from_raw(pid), sig).map_err(std::io::Error::other)
}

#[cfg(not(unix))]
fn signal(_pid: u32, _stop: bool) -> std::io::Result<()> {
    Err(std::io::Error::other("pause is not supported on this OS"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAY: &str = "Albert              en_US    # Hello! My name is Albert.
Daniel              en_GB    # Hello! My name is Daniel.
Eddy (English (UK)) en_GB    # Hello! My name is Eddy.
Grandma (English (US)) en_US    # Hello! My name is Grandma.
Milena              ru_RU    # Здравствуйте! Меня зовут Милена.
Milena (Enhanced)   ru_RU    # Здравствуйте! Меня зовут Милена.
Thomas              fr_FR    # Bonjour, je m’appelle Thomas.
Yuri (Premium)      ru_RU    # Здравствуйте! Меня зовут Юрий.
garbage line
";

    const ESPEAK: &str =
        "Pty Language       Age/Gender VoiceName          File                 Other Languages
 5  af              --/M      Afrikaans          gmw/af
 2  en-gb           --/M      English_(Great_Britain) gmw/en
 2  en-us           --/M      English_(America)  gmw/en-US
 5  ru              --/M      Russian            zle/ru
 5  ru-LV           --/M      Russian_(Latvia)   zle/ru-LV
";

    /// add-tts "Voices listing parser" (say).
    #[test]
    fn voices_listing_parser_say() {
        let v = parse_say_voices(SAY);
        assert_eq!(v.len(), 8, "{v:?}");
        let eddy = v.iter().find(|x| x.name.starts_with("Eddy")).unwrap();
        assert_eq!(eddy.id, "Eddy (English (UK))");
        assert_eq!((eddy.lang.as_str(), eddy.locale.as_str()), ("en", "en_GB"));
        let ru: Vec<_> = ru_en(v.clone()).into_iter().map(|x| x.name).collect();
        assert_eq!(
            ru,
            [
                "Milena",
                "Milena (Enhanced)",
                "Yuri (Premium)",
                "Albert",
                "Daniel",
                "Eddy (English (UK))",
                "Grandma (English (US))"
            ]
        );
    }

    /// add-tts "Voices listing parser" (espeak-ng).
    #[test]
    fn voices_listing_parser_espeak() {
        let v = parse_espeak_voices(ESPEAK);
        let ids: Vec<_> = v.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["af", "en-gb", "en-us", "ru", "ru-LV"]);
        assert_eq!(v[1].name, "English (Great Britain)");
        assert_eq!(ru_en(v).len(), 4);
        let p = piper_voice(Path::new("/v/ru_RU-irina-medium.onnx"));
        assert_eq!(
            (p.lang.as_str(), p.name.as_str()),
            ("ru", "ru_RU-irina-medium")
        );
    }

    fn finder(have: &'static [&'static str]) -> impl Fn(&str) -> Option<PathBuf> {
        move |n| {
            have.contains(&n)
                .then(|| PathBuf::from(format!("/usr/bin/{n}")))
        }
    }

    /// add-tts "No voice on Linux".
    #[test]
    fn no_voice_on_linux() {
        let e = probe_with(Os::Linux, finder(&["paplay"]), None).unwrap_err();
        assert!(e.0.starts_with("нет голоса"), "{e}");
        assert!(e.0.contains("espeak-ng"));
        let e = probe_with(Os::Linux, finder(&["espeak-ng"]), None).unwrap_err();
        assert_eq!(e.0, NO_PLAYER_LINUX);
        let s = probe_with(Os::Linux, finder(&["espeak-ng", "aplay"]), None).unwrap();
        assert_eq!(s.synth.name(), "espeak-ng");
        assert_eq!(s.player.1, ["-q"]);
        let s = probe_with(Os::Macos, finder(&["say", "afplay"]), None).unwrap();
        assert_eq!(s.synth.name(), "say");
        assert!(probe_with(Os::Macos, finder(&["say"]), None).is_err());
    }

    #[test]
    fn piper_needs_a_model_file() {
        let dir = tempfile::tempdir().unwrap();
        let model = dir.path().join("ru_RU-irina-medium.onnx");
        let have = finder(&["piper", "espeak-ng", "paplay"]);
        // configured but missing: espeak-ng
        let s = probe_with(Os::Linux, &have, Some(&model)).unwrap();
        assert_eq!(s.synth.name(), "espeak-ng");
        std::fs::write(&model, b"x").unwrap();
        let s = probe_with(Os::Linux, &have, Some(&model)).unwrap();
        assert_eq!(s.synth.name(), "piper");
    }

    #[test]
    fn render_commands_take_text_on_stdin() {
        let out = Path::new("/tmp/p1.wav");
        let (p, a) = render_command(&Synth::Say("/usr/bin/say".into()), Some("Milena"), 200, out);
        assert_eq!(p, PathBuf::from("/usr/bin/say"));
        assert_eq!(
            a.join(" "),
            "-v Milena -r 200 -o /tmp/p1.wav --file-format=WAVE --data-format=LEI16@22050 -f -"
        );
        let (_, a) = render_command(&Synth::EspeakNg("espeak-ng".into()), None, 1000, out);
        assert_eq!(a.join(" "), "-s 400 -w /tmp/p1.wav --stdin");
        let piper = Synth::Piper {
            program: "piper".into(),
            model: "/m/ru.onnx".into(),
        };
        let (_, a) = render_command(&piper, None, 90, out);
        assert_eq!(
            a.join(" "),
            "--model /m/ru.onnx --length_scale 2.00 --output_file /tmp/p1.wav"
        );
        assert!(voices_command(&piper).is_none());
    }

    fn wav(extra_chunk: bool, data: usize) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WAVE".to_vec();
        b.extend(b"fmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes()); // PCM
        b.extend(1u16.to_le_bytes()); // mono
        b.extend(22050u32.to_le_bytes());
        b.extend(44100u32.to_le_bytes()); // byte rate
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        if extra_chunk {
            b.extend(b"FLLR");
            b.extend(3u32.to_le_bytes());
            b.extend([0, 0, 0, 0]); // odd size + pad byte
        }
        b.extend(b"data");
        b.extend((data as u32).to_le_bytes());
        b.extend(vec![0; data]);
        b
    }

    #[test]
    fn wav_duration_skips_padding_chunks() {
        assert_eq!(
            wav_duration(&wav(false, 44100)),
            Some(Duration::from_secs(1))
        );
        assert_eq!(
            wav_duration(&wav(true, 22050)),
            Some(Duration::from_millis(500))
        );
        assert_eq!(wav_duration(b"not a wav"), None);
    }
}
