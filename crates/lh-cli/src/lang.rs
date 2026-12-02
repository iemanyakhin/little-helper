//! The language of the CLI's human output (spec: localization, "CLI in the UI language").
//!
//! `LH_LANG=ru|en` wins; otherwise `ui.language` from the daemon's effective settings; Russian
//! when neither is available. `--json` output is never localized.

use std::sync::OnceLock;

use lh_client::Daemon;
pub use lh_core::i18n::{Lang, t};

static LANG: OnceLock<Lang> = OnceLock::new();

/// `ui.language` in the effective settings, when it is a known language.
fn settings_lang(values: &serde_json::Value) -> Option<Lang> {
    Lang::parse(values.get("ui")?.get("language")?.as_str()?)
}

/// The language for this run (asked once; a failure to read settings means Russian).
pub async fn get(d: &Daemon) -> Lang {
    if let Some(l) = LANG.get() {
        return *l;
    }
    let l = match std::env::var("LH_LANG").ok().and_then(|v| Lang::parse(&v)) {
        Some(l) => l,
        None => match d.settings().await {
            Ok(s) => settings_lang(&s.values).unwrap_or_default(),
            Err(_) => Lang::default(),
        },
    };
    *LANG.get_or_init(|| l)
}

/// The language when no daemon call is wanted: `LH_LANG`, the cached value, or Russian.
pub fn cached() -> Lang {
    LANG.get().copied().unwrap_or_else(|| {
        std::env::var("LH_LANG")
            .ok()
            .and_then(|v| Lang::parse(&v))
            .unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_from_settings() {
        let v = serde_json::json!({"ui": {"language": "en"}});
        assert_eq!(settings_lang(&v), Some(Lang::En));
        assert_eq!(settings_lang(&serde_json::json!({})), None);
        assert_eq!(
            settings_lang(&serde_json::json!({"ui": {"language": "de"}})),
            None
        );
    }
}
