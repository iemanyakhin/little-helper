//! The whisper.cpp models we offer (ADR 0009): `small` by default, `medium-q5_0` as «Точнее».
//! Files come from Hugging Face (`ggerganov/whisper.cpp`) and are checked against the SHA-256
//! below before use.

use std::path::{Path, PathBuf};

use serde::Serialize;

/// Where models are downloaded from (the daemon can override it for tests).
pub const BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

/// The default model.
pub const DEFAULT_MODEL: &str = "small";

/// Folder under the cache directory.
pub const DIR: &str = "stt";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ModelSpec {
    /// Id in settings (`voice_input.model`).
    pub id: &'static str,
    /// File name, also the download path under [`BASE_URL`].
    pub file: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// Offered models, default first.
pub const MODELS: [ModelSpec; 2] = [
    ModelSpec {
        id: "small",
        file: "ggml-small.bin",
        bytes: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
    ModelSpec {
        id: "medium-q5_0",
        file: "ggml-medium-q5_0.bin",
        bytes: 539_212_467,
        sha256: "19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f",
    },
];

pub fn find(id: &str) -> Option<ModelSpec> {
    MODELS.iter().copied().find(|m| m.id == id)
}

/// The model file in `cache_dir`.
pub fn path(cache_dir: &Path, m: &ModelSpec) -> PathBuf {
    cache_dir.join(DIR).join(m.file)
}

/// The partial download next to it.
pub fn part_path(cache_dir: &Path, m: &ModelSpec) -> PathBuf {
    cache_dir.join(DIR).join(format!("{}.part", m.file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_offered_and_paths_live_in_cache() {
        let m = find(DEFAULT_MODEL).unwrap();
        assert_eq!(m.file, "ggml-small.bin");
        let p = path(Path::new("/c"), &m);
        assert_eq!(p, PathBuf::from("/c/stt/ggml-small.bin"));
        assert!(part_path(Path::new("/c"), &m).ends_with("ggml-small.bin.part"));
        assert!(
            find("base").is_none(),
            "base loses dates in Russian (ADR 0009)"
        );
        for m in MODELS {
            assert_eq!(m.sha256.len(), 64);
        }
    }
}
