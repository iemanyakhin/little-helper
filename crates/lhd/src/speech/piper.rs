//! Natural voices (change simplify-voice-ux; ADR 0009, amendment 2026-12-04): Piper (VITS)
//! neural voices run by sherpa-onnx's `sherpa-onnx-offline-tts`, a helper process downloaded on
//! demand like the whisper.cpp models.
//!
//! - **Why a helper and why sherpa-onnx.** Piper's own macOS build does not start (it lacks its
//!   `libespeak-ng` dylib), and linking a phonemizer into `lhd` would put espeak-ng (GPL-3) and
//!   ONNX Runtime into our binary. sherpa-onnx 1.13.8 ships a self-contained
//!   `sherpa-onnx-offline-tts` (+ `libonnxruntime`) for macOS arm64/x64 and Linux x64/arm64 that
//!   runs the Piper voices with espeak-ng inside; 2.x dropped espeak, so the version is pinned.
//!   As a separate program it keeps `unsafe` and GPL code out of our crates (ADR 0008).
//! - **What is downloaded**, each archive checked against the SHA-256 below before use: the
//!   engine (~20 MB) and the espeak-ng data (~7 MB) once, then each voice (~67 MB). Files live
//!   in `<cache>/tts/piper/`: `runtime/{bin,lib}`, `espeak-ng-data/`, `voices/<id>/`. Only the
//!   files we need are extracted; entries with `..` or links are ignored. A part is ready when
//!   its `.sha256` marker holds the archive's hash.
//! - **The text** goes to the helper as its last argument (it has no stdin mode): visible to
//!   the user's own processes for the second it runs, never written to disk or logged — its
//!   error output, which echoes the text, is not logged either.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use futures::StreamExt;
use lh_platform::speech::Voice;
use lh_proto::speech::PiperVoiceInfo;
use tokio::io::AsyncWriteExt;

/// Pinned sherpa-onnx release (2.x has no espeak-ng phonemizer for Piper voices).
pub const SHERPA_VERSION: &str = "1.13.8";
/// Where the archives come from (tests: a local server).
pub const BASE_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";
/// Folder under the cache directory.
pub const DIR: &str = "tts/piper";
/// The helper program inside the engine archive.
pub const PROGRAM: &str = "sherpa-onnx-offline-tts";
/// Prefix of Piper voice ids in settings and requests.
pub const PREFIX: &str = "piper:";
/// Longest a helper may take to render one paragraph.
const RENDER_TIMEOUT: Duration = Duration::from_secs(60);

/// One downloadable archive (`tar.bz2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archive {
    /// Path under the base URL.
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

fn archive(path: &str, bytes: u64, sha256: &str) -> Archive {
    Archive {
        path: path.into(),
        bytes,
        sha256: sha256.into(),
    }
}

/// One offered voice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceSpec {
    /// Piper's name: `ru_RU-irina-medium`.
    pub id: String,
    /// Name to show.
    pub name: String,
    pub lang: String,
    pub gender: String,
    pub archive: Archive,
}

/// What can be downloaded on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub base_url: String,
    /// The engine for this OS and CPU; `None`: no build (Piper voices are not offered).
    pub runtime: Option<Archive>,
    pub espeak: Archive,
    pub voices: Vec<VoiceSpec>,
}

/// The engine archive for `os`/`arch` (`std::env::consts` names).
pub fn runtime_for(os: &str, arch: &str) -> Option<Archive> {
    let v = SHERPA_VERSION;
    let (name, bytes, sha) = match (os, arch) {
        ("macos", "aarch64") => (
            "osx-arm64-shared",
            20_314_448,
            "b10e5c7e2c30ea03de9c442655d14860d9edc475c6251d58a8f5f06e913a1d56",
        ),
        ("macos", "x86_64") => (
            "osx-x64-shared",
            22_846_038,
            "54aad64acee9d2d596535a6080d6f22602a720af5460e1d50461b1e1b06bee40",
        ),
        ("linux", "x86_64") => (
            "linux-x64-shared",
            28_156_791,
            "c0bdb7907d3a74bba1d55d22bf4d9fa75586cf1530614ebe88a27b9118e015c4",
        ),
        ("linux", "aarch64") => (
            "linux-aarch64-shared-cpu",
            28_091_778,
            "4e3734f82bc1379fd91f219f5869c7e9d03b7a4f7561907d8abca4849c51a789",
        ),
        _ => return None,
    };
    Some(archive(
        &format!("v{v}/sherpa-onnx-v{v}-{name}.tar.bz2"),
        bytes,
        sha,
    ))
}

impl Catalog {
    /// The voices we offer, for this computer.
    pub fn builtin() -> Catalog {
        let voice = |id: &str, name: &str, gender: &str, bytes: u64, sha: &str| VoiceSpec {
            id: id.into(),
            name: name.into(),
            lang: id[..2].to_string(),
            gender: gender.into(),
            archive: archive(&format!("tts-models/vits-piper-{id}.tar.bz2"), bytes, sha),
        };
        Catalog {
            base_url: BASE_URL.into(),
            runtime: runtime_for(std::env::consts::OS, std::env::consts::ARCH),
            espeak: archive(
                "tts-models/espeak-ng-data.tar.bz2",
                7_252_012,
                "4135ccf82e1f40613491c0874d4945ae9e9c7840933d8e25a6f9e003d9ebf533",
            ),
            voices: vec![
                voice(
                    "ru_RU-irina-medium",
                    "Ирина",
                    "female",
                    67_153_308,
                    "1fc0f54e5e084fe287c07909f2f6e0ba6d857864cf800e3ab80286a4e8233008",
                ),
                voice(
                    "ru_RU-denis-medium",
                    "Денис",
                    "male",
                    67_190_991,
                    "efa4c18e0b5e32b81d1b6df36b9d312831e5d545200e27848ef926a4cd930300",
                ),
                voice(
                    "ru_RU-dmitri-medium",
                    "Дмитрий",
                    "male",
                    67_188_551,
                    "c86d0803737de13d441923ff3b3f309482fab8d7af3ec85949942809eb9a3660",
                ),
                voice(
                    "ru_RU-ruslan-medium",
                    "Руслан",
                    "male",
                    67_210_684,
                    "0690b1cad01f86e8db9ba988af24898bdc1af774e23cb2e46b9c730269b6fd83",
                ),
                voice(
                    "en_US-amy-medium",
                    "Amy",
                    "female",
                    67_223_746,
                    "9a5d1fc497f85e8022b785bff5f8105203b1e33099ee6265203efc70b0cb0264",
                ),
                voice(
                    "en_US-lessac-medium",
                    "Lessac",
                    "female",
                    67_230_653,
                    "9e3febfacf0abf4270172d2958bcec246032b7e88efc2720840cc80c93de334e",
                ),
            ],
        }
    }
}

/// `ru_RU-irina-medium` from `piper:ru_RU-irina-medium` (or the bare id).
pub fn bare_id(id: &str) -> &str {
    id.strip_prefix(PREFIX).unwrap_or(id)
}

/// Which files of an archive we keep, and where (relative to the part's folder).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Runtime,
    Espeak,
    Voice,
}

/// The destination of an archive entry, or `None` to skip it.
pub fn pick(part: Part, entry: &Path) -> Option<PathBuf> {
    if entry
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return None;
    }
    let s = entry.to_string_lossy();
    let rest = s.split_once('/').map(|(_, r)| r);
    match part {
        Part::Runtime => {
            let rest = rest?;
            (rest == format!("bin/{PROGRAM}")
                || rest
                    .strip_prefix("lib/libonnxruntime")
                    .is_some_and(|r| !r.contains('/')))
            .then(|| PathBuf::from(rest))
        }
        Part::Espeak => s
            .strip_prefix("espeak-ng-data/")
            .filter(|r| !r.is_empty())
            .map(PathBuf::from),
        Part::Voice => match rest? {
            r if r.contains('/') => None,
            r if r.ends_with(".onnx") => Some("model.onnx".into()),
            "tokens.txt" | "MODEL_CARD" => Some(PathBuf::from(rest?)),
            _ => None,
        },
    }
}

/// Extract the picked entries of a `tar.bz2` into `dest`; returns how many were written.
pub fn extract(archive: &Path, dest: &Path, part: Part) -> std::io::Result<usize> {
    let f = std::fs::File::open(archive)?;
    let mut ar = tar::Archive::new(bzip2::read::BzDecoder::new(std::io::BufReader::new(f)));
    let mut n = 0;
    for entry in ar.entries()? {
        let mut e = entry?;
        if !e.header().entry_type().is_file() {
            continue;
        }
        let path = e.path()?.into_owned();
        let Some(rel) = pick(part, &path) else {
            continue;
        };
        let to = dest.join(rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = std::fs::File::create(&to)?;
        std::io::copy(&mut e, &mut out)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let exec = e.header().mode().unwrap_or(0) & 0o111 != 0;
            std::fs::set_permissions(
                &to,
                std::fs::Permissions::from_mode(if exec { 0o755 } else { 0o644 }),
            )?;
        }
        n += 1;
    }
    Ok(n)
}

/// Program and arguments that render `text` with the voice in `voice_dir` into `out` at
/// `rate` words per minute.
pub fn render_command(
    root: &Path,
    voice_dir: &Path,
    rate: u32,
    threads: usize,
    out: &Path,
    text: &str,
) -> (PathBuf, Vec<String>) {
    use lh_platform::speech::{DEFAULT_RATE, MAX_RATE, MIN_RATE};
    // Piper's pace is a length scale: 1.0 is its natural pace (about DEFAULT_RATE)
    let scale = f64::from(DEFAULT_RATE) / f64::from(rate.clamp(MIN_RATE, MAX_RATE));
    // the helper reads `--…` as an option, even as the text
    let text = if text.starts_with('-') {
        format!(" {text}")
    } else {
        text.to_string()
    };
    (
        root.join("runtime/bin").join(PROGRAM),
        vec![
            format!("--vits-model={}", voice_dir.join("model.onnx").display()),
            format!("--vits-tokens={}", voice_dir.join("tokens.txt").display()),
            format!("--vits-data-dir={}", root.join("espeak-ng-data").display()),
            format!("--vits-length-scale={scale:.2}"),
            format!("--num-threads={threads}"),
            format!("--output-filename={}", out.display()),
            text,
        ],
    )
}

/// Download state of one voice.
#[derive(Debug, Clone, Default)]
struct Download {
    running: bool,
    downloaded: u64,
    total: u64,
    error: Option<String>,
}

/// The downloaded Piper voices and their downloads.
pub struct Piper {
    root: PathBuf,
    catalog: Catalog,
    downloads: Mutex<HashMap<String, Download>>,
    /// One archive at a time: voices share the engine and the espeak-ng data.
    fetching: tokio::sync::Mutex<()>,
    me: OnceLock<Weak<Piper>>,
}

impl Piper {
    pub fn new(cache_dir: &Path, catalog: Catalog) -> Arc<Piper> {
        let p = Arc::new(Piper {
            root: cache_dir.join(DIR),
            catalog,
            downloads: Mutex::new(HashMap::new()),
            fetching: tokio::sync::Mutex::new(()),
            me: OnceLock::new(),
        });
        let _ = p.me.set(Arc::downgrade(&p));
        p
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn spec(&self, id: &str) -> Option<&VoiceSpec> {
        let id = bare_id(id);
        self.catalog.voices.iter().find(|v| v.id == id)
    }

    fn voice_dir(&self, id: &str) -> PathBuf {
        self.root.join("voices").join(bare_id(id))
    }

    fn part_dir(&self, part: Part, id: &str) -> PathBuf {
        match part {
            Part::Runtime => self.root.join("runtime"),
            Part::Espeak => self.root.join("espeak-ng-data"),
            Part::Voice => self.voice_dir(id),
        }
    }

    fn ready(&self, dir: &Path, a: &Archive) -> bool {
        std::fs::read_to_string(dir.join(".sha256")).is_ok_and(|s| s.trim() == a.sha256)
    }

    /// The engine and the espeak-ng data are here.
    pub fn engine_ready(&self) -> bool {
        self.catalog.runtime.as_ref().is_some_and(|r| {
            self.ready(&self.root.join("runtime"), r)
                && self.ready(&self.root.join("espeak-ng-data"), &self.catalog.espeak)
        })
    }

    pub fn voice_ready(&self, id: &str) -> bool {
        self.spec(id)
            .is_some_and(|s| self.engine_ready() && self.ready(&self.voice_dir(&s.id), &s.archive))
    }

    /// Voices ready to speak, as the speaker lists them (`piper:<id>`).
    pub fn installed(&self) -> Vec<Voice> {
        self.catalog
            .voices
            .iter()
            .filter(|v| self.voice_ready(&v.id))
            .map(|v| Voice {
                id: format!("{PREFIX}{}", v.id),
                name: format!("{} (Piper)", v.name),
                lang: v.lang.clone(),
                locale: v.id.split('-').next().unwrap_or("").to_string(),
            })
            .collect()
    }

    /// Archives a voice still needs, in download order.
    fn missing(&self, spec: &VoiceSpec) -> Vec<(Part, Archive)> {
        let mut out = vec![];
        if let Some(r) = &self.catalog.runtime
            && !self.ready(&self.root.join("runtime"), r)
        {
            out.push((Part::Runtime, r.clone()));
        }
        if !self.ready(&self.root.join("espeak-ng-data"), &self.catalog.espeak) {
            out.push((Part::Espeak, self.catalog.espeak.clone()));
        }
        if !self.ready(&self.voice_dir(&spec.id), &spec.archive) {
            out.push((Part::Voice, spec.archive.clone()));
        }
        out
    }

    /// Bytes of the engine still to download (0 once it is here).
    pub fn engine_bytes(&self) -> u64 {
        if self.catalog.runtime.is_none() || self.engine_ready() {
            return 0;
        }
        let mut n = 0;
        if let Some(r) = &self.catalog.runtime
            && !self.ready(&self.root.join("runtime"), r)
        {
            n += r.bytes;
        }
        if !self.ready(&self.root.join("espeak-ng-data"), &self.catalog.espeak) {
            n += self.catalog.espeak.bytes;
        }
        n
    }

    /// The offered voices with their state (none where the engine has no build).
    pub fn catalog(&self) -> Vec<PiperVoiceInfo> {
        if self.catalog.runtime.is_none() {
            return vec![];
        }
        let d = self.downloads.lock().expect("downloads").clone();
        self.catalog
            .voices
            .iter()
            .map(|v| {
                let dl = d.get(&v.id).cloned().unwrap_or_default();
                let state = if self.voice_ready(&v.id) {
                    "ready"
                } else if dl.running {
                    "downloading"
                } else if dl.error.is_some() {
                    "failed"
                } else {
                    "missing"
                };
                PiperVoiceInfo {
                    id: format!("{PREFIX}{}", v.id),
                    name: v.name.clone(),
                    lang: v.lang.clone(),
                    gender: v.gender.clone(),
                    bytes: v.archive.bytes,
                    state: state.into(),
                    downloaded: dl.downloaded,
                    total: dl.total,
                    error: if state == "failed" { dl.error } else { None },
                }
            })
            .collect()
    }

    /// Start downloading voice `id` (and the engine when missing) unless it is ready or
    /// already downloading.
    pub fn start_download(&self, id: &str) -> Result<(), String> {
        if self.catalog.runtime.is_none() {
            return Err(
                "нет сборки голосового движка для этого компьютера / no neural voice engine for this computer"
                    .into(),
            );
        }
        let spec = self.spec(id).cloned().ok_or_else(|| {
            let ids: Vec<&str> = self.catalog.voices.iter().map(|v| v.id.as_str()).collect();
            format!("unknown voice `{id}`; use one of {}", ids.join(", "))
        })?;
        if self.voice_ready(&spec.id) {
            return Ok(());
        }
        {
            let mut d = self.downloads.lock().expect("downloads");
            let e = d.entry(spec.id.clone()).or_default();
            if e.running {
                return Ok(());
            }
            *e = Download {
                running: true,
                downloaded: 0,
                total: self.missing(&spec).iter().map(|(_, a)| a.bytes).sum(),
                error: None,
            };
        }
        let me = self.me.get().and_then(Weak::upgrade).expect("piper");
        tokio::spawn(async move {
            let r = me.fetch_voice(&spec).await;
            let mut d = me.downloads.lock().expect("downloads");
            let e = d.entry(spec.id.clone()).or_default();
            e.running = false;
            match r {
                Ok(()) => {
                    tracing::info!(voice = %spec.id, "speech: piper voice downloaded");
                    drop(d);
                    me.warm_up(&spec.id);
                }
                Err(err) => {
                    tracing::warn!(voice = %spec.id, "speech: piper voice download failed: {err}");
                    e.error = Some(err);
                }
            }
        });
        Ok(())
    }

    async fn fetch_voice(&self, spec: &VoiceSpec) -> Result<(), String> {
        let _one = self.fetching.lock().await;
        lh_models::client::init_tls();
        tokio::fs::create_dir_all(&self.root)
            .await
            .map_err(|e| format!("{}: {e}", self.root.display()))?;
        let mut done = 0u64;
        for (part, a) in self.missing(spec) {
            let file = a.path.rsplit('/').next().unwrap_or("archive").to_string();
            let tmp = self.root.join(format!(".{file}.part"));
            let r = self.fetch_archive(&spec.id, &a, &tmp, done).await;
            let r = match r {
                Ok(()) => self.install(part, &spec.id, &a, &tmp).await,
                Err(e) => Err(e),
            };
            let _ = tokio::fs::remove_file(&tmp).await;
            r?;
            done += a.bytes;
        }
        Ok(())
    }

    async fn fetch_archive(
        &self,
        id: &str,
        a: &Archive,
        part: &Path,
        before: u64,
    ) -> Result<(), String> {
        let url = format!("{}/{}", self.catalog.base_url.trim_end_matches('/'), a.path);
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
            if n > a.bytes {
                return Err(format!("{url}: larger than the expected {} bytes", a.bytes));
            }
            hash.update(&chunk);
            f.write_all(&chunk)
                .await
                .map_err(|e| format!("{}: {e}", part.display()))?;
            if let Some(d) = self.downloads.lock().expect("downloads").get_mut(id) {
                d.downloaded = before + n;
            }
        }
        f.flush().await.map_err(|e| e.to_string())?;
        drop(f);
        if n != a.bytes {
            return Err(format!(
                "{url}: got {n} bytes, expected {} (interrupted?)",
                a.bytes
            ));
        }
        let got: String = hash
            .finish()
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if got != a.sha256 {
            return Err(format!("{url}: SHA-256 mismatch ({got})"));
        }
        Ok(())
    }

    /// Extract a checked archive next to its final folder, then swap it in.
    async fn install(&self, part: Part, id: &str, a: &Archive, file: &Path) -> Result<(), String> {
        let dest = self.part_dir(part, id);
        let staging = dest.with_file_name(format!(
            ".{}.new",
            dest.file_name().unwrap_or_default().to_string_lossy()
        ));
        let (file, st, sha) = (file.to_path_buf(), staging.clone(), a.sha256.clone());
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let _ = std::fs::remove_dir_all(&st);
            std::fs::create_dir_all(&st).map_err(|e| e.to_string())?;
            let n = extract(&file, &st, part).map_err(|e| format!("cannot unpack: {e}"))?;
            let needed: &[&str] = match part {
                Part::Runtime => &["bin/sherpa-onnx-offline-tts"],
                Part::Espeak => &[],
                Part::Voice => &["model.onnx", "tokens.txt"],
            };
            if n == 0 || needed.iter().any(|f| !st.join(f).is_file()) {
                let _ = std::fs::remove_dir_all(&st);
                return Err("the archive lacks the expected files".into());
            }
            std::fs::write(st.join(".sha256"), sha).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())??;
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| e.to_string())?;
        }
        let _ = tokio::fs::remove_dir_all(&dest).await;
        tokio::fs::rename(&staging, &dest)
            .await
            .map_err(|e| e.to_string())
    }

    /// Render a word once in the background: macOS checks a newly downloaded program on its
    /// first start (~1 s), better now than on the first reading.
    fn warm_up(&self, id: &str) {
        let Some(me) = self.me.get().and_then(Weak::upgrade) else {
            return;
        };
        let id = id.to_string();
        tokio::spawn(async move {
            let Ok(dir) = tempfile::Builder::new().prefix("lh-piper-warm-").tempdir() else {
                return;
            };
            let started = std::time::Instant::now();
            match me
                .render("Готово.", &id, 180, &dir.path().join("w.wav"))
                .await
            {
                Ok(()) => tracing::info!(
                    ms = started.elapsed().as_millis() as u64,
                    "speech: piper warmed up"
                ),
                Err(e) => tracing::warn!("speech: piper warm-up failed: {e}"),
            }
        });
    }

    /// Render `text` with voice `id` into the WAV file `out`.
    pub async fn render(&self, text: &str, id: &str, rate: u32, out: &Path) -> Result<(), String> {
        if !self.voice_ready(id) {
            return Err(format!("the voice {} is not downloaded", bare_id(id)));
        }
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().min(4))
            .unwrap_or(2);
        let (program, args) =
            render_command(&self.root, &self.voice_dir(id), rate, threads, out, text);
        let child = tokio::process::Command::new(&program)
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            // its output repeats the text: never logged
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("cannot start piper: {e}"))?;
        let st = tokio::time::timeout(RENDER_TIMEOUT, child.wait_with_output())
            .await
            .map_err(|_| "piper took too long".to_string())?
            .map_err(|e| format!("piper: {e}"))?
            .status;
        if !st.success() {
            return Err(format!("piper failed ({st})"));
        }
        if !out.is_file() {
            return Err("piper wrote no audio".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_offers_russian_and_english_with_checksums() {
        let c = Catalog::builtin();
        let ids: Vec<&str> = c.voices.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "ru_RU-irina-medium",
                "ru_RU-denis-medium",
                "ru_RU-dmitri-medium",
                "ru_RU-ruslan-medium",
                "en_US-amy-medium",
                "en_US-lessac-medium"
            ]
        );
        for v in &c.voices {
            assert_eq!(v.archive.sha256.len(), 64);
            assert!(v.lang == "ru" || v.lang == "en");
        }
        for (os, arch) in [
            ("macos", "aarch64"),
            ("macos", "x86_64"),
            ("linux", "x86_64"),
            ("linux", "aarch64"),
        ] {
            let r = runtime_for(os, arch).unwrap();
            assert!(r.path.starts_with("v1.13.8/sherpa-onnx-v1.13.8-"), "{r:?}");
        }
        assert!(runtime_for("windows", "x86_64").is_none());
        assert_eq!(bare_id("piper:ru_RU-irina-medium"), "ru_RU-irina-medium");
    }

    #[test]
    fn only_needed_entries_are_extracted() {
        let p = |part, s: &str| pick(part, Path::new(s)).map(|p| p.display().to_string());
        let rt = "sherpa-onnx-v1.13.8-osx-arm64-shared";
        assert_eq!(
            p(Part::Runtime, &format!("{rt}/bin/sherpa-onnx-offline-tts")).as_deref(),
            Some("bin/sherpa-onnx-offline-tts")
        );
        assert_eq!(
            p(Part::Runtime, &format!("{rt}/lib/libonnxruntime.dylib")).as_deref(),
            Some("lib/libonnxruntime.dylib")
        );
        assert_eq!(p(Part::Runtime, &format!("{rt}/bin/sherpa-onnx")), None);
        assert_eq!(
            p(Part::Runtime, &format!("{rt}/lib/libsherpa-onnx-c-api.so")),
            None
        );
        assert_eq!(
            p(Part::Espeak, "espeak-ng-data/ru_dict").as_deref(),
            Some("ru_dict")
        );
        assert_eq!(
            p(Part::Espeak, "espeak-ng-data/voices/!v/f1").as_deref(),
            Some("voices/!v/f1")
        );
        let v = "vits-piper-ru_RU-irina-medium";
        assert_eq!(
            p(Part::Voice, &format!("{v}/ru_RU-irina-medium.onnx")).as_deref(),
            Some("model.onnx")
        );
        assert_eq!(
            p(Part::Voice, &format!("{v}/tokens.txt")).as_deref(),
            Some("tokens.txt")
        );
        assert_eq!(
            p(Part::Voice, &format!("{v}/ru_RU-irina-medium.onnx.json")),
            None
        );
        assert_eq!(p(Part::Voice, &format!("{v}/espeak-ng-data/ru_dict")), None);
        assert_eq!(p(Part::Voice, "../x/tokens.txt"), None);
        assert_eq!(p(Part::Espeak, "/espeak-ng-data/x"), None);
    }

    #[test]
    fn render_command_passes_voice_rate_and_text_last() {
        let (prog, a) = render_command(
            Path::new("/c/tts/piper"),
            Path::new("/c/tts/piper/voices/ru_RU-irina-medium"),
            90,
            4,
            Path::new("/t/p0.wav"),
            "--Привет",
        );
        assert_eq!(
            prog,
            PathBuf::from("/c/tts/piper/runtime/bin/sherpa-onnx-offline-tts")
        );
        assert_eq!(
            a,
            [
                "--vits-model=/c/tts/piper/voices/ru_RU-irina-medium/model.onnx",
                "--vits-tokens=/c/tts/piper/voices/ru_RU-irina-medium/tokens.txt",
                "--vits-data-dir=/c/tts/piper/espeak-ng-data",
                "--vits-length-scale=2.00",
                "--num-threads=4",
                "--output-filename=/t/p0.wav",
                " --Привет",
            ]
        );
    }

    /// Live check against the real archives: `LH_TEST_PIPER_LIVE=1` downloads the engine and
    /// Irina (~95 MB) into a temp cache and renders two phrases to WAV files (no sound),
    /// printing the render times (first-audio latency, ADR 0009 amendment).
    #[tokio::test]
    async fn live_download_and_render() {
        if std::env::var_os("LH_TEST_PIPER_LIVE").is_none() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let p = Piper::new(dir.path(), Catalog::builtin());
        p.start_download("ru_RU-irina-medium").unwrap();
        for _ in 0..1200 {
            let c = p.catalog();
            if c[0].state != "downloading" {
                assert_eq!(c[0].state, "ready", "{:?}", c[0]);
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        for text in [
            "Привет! Так звучит мой новый голос.",
            "Сегодня у тебя три встречи: в десять созвон с командой по проекту, в двенадцать обед с Анной, а в пятнадцать ноль-ноль ревью документа.",
        ] {
            let out = dir.path().join("out.wav");
            let t = std::time::Instant::now();
            p.render(text, "piper:ru_RU-irina-medium", 180, &out)
                .await
                .unwrap();
            let ms = t.elapsed().as_millis();
            let len = lh_platform::speech::wav_duration(&std::fs::read(&out).unwrap()).unwrap();
            eprintln!(
                "piper: {} chars → {:.1} s of speech in {ms} ms",
                text.chars().count(),
                len.as_secs_f64()
            );
            assert!(len.as_secs_f64() > 1.0);
        }
    }
}
