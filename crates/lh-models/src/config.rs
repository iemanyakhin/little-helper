//! Provider configuration: built-in presets plus `providers.yaml` (spec: model-providers).
//!
//! `providers.yaml` is a map from provider id to fields; every field is optional for a preset
//! (field-wise override), `protocol` and `base_url` are required for a new provider:
//!
//! ```yaml
//! kimi:
//!   protocol: openai-responses        # openai-responses | anthropic-messages | chat-completions
//!   base_url: https://api.moonshot.ai/v1
//! local:
//!   protocol: chat-completions
//!   base_url: http://127.0.0.1:8080/v1
//!   key: none                         # keychain:<account> | env:<VAR> | oauth:<name> | none
//!   models: [qwen3]
//!   idle_timeout_s: 60
//!   headers: {X-Title: Little Helper}  # merged key by key into the preset's headers
//!   local: true                       # runs on this machine: may see private memory facts
//!   reasoning: {qwen3: off, "*": low} # per-model reasoning default (off|low|medium|high)
//!   generation:                       # per-model generation defaults (`*` for any other model);
//!     "*": {temperature: 0, max_tokens: 512, deadline_s: 60, idle_timeout_s: 15}
//!     qwen3:8b: {max_tokens: 1024, top_p: 0.9, stop: ["</answer>"]}
//! ```
//!
//! A request's own value wins over the model's entry, which wins over `*`, field by field.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use serde::Deserialize;

use crate::{ChatRequest, ErrorKind, ModelError, Reasoning};

/// File name of the user's provider configuration inside the config directory.
pub const FILE_NAME: &str = "providers.yaml";

/// Default idle limit: a stream fails with `timeout` when no bytes arrive for this long.
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(120);

/// Generation defaults for one model (or `*`) of a provider, used where a request sets nothing
/// (spec: model-providers, "Generation defaults per model").
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenerationDefaults {
    #[serde(default)]
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub temperature: Option<f64>,
    #[serde(default)]
    pub top_p: Option<f64>,
    #[serde(default)]
    pub stop: Option<Vec<String>>,
    /// Total wall time of a call, in seconds.
    #[serde(default)]
    pub deadline_s: Option<f64>,
    /// Longest silence between stream chunks, in seconds.
    #[serde(default)]
    pub idle_timeout_s: Option<f64>,
}

impl GenerationDefaults {
    /// `self` with unset fields taken from `other`.
    fn or(&self, other: &GenerationDefaults) -> GenerationDefaults {
        GenerationDefaults {
            max_tokens: self.max_tokens.or(other.max_tokens),
            temperature: self.temperature.or(other.temperature),
            top_p: self.top_p.or(other.top_p),
            stop: self.stop.clone().or_else(|| other.stop.clone()),
            deadline_s: self.deadline_s.or(other.deadline_s),
            idle_timeout_s: self.idle_timeout_s.or(other.idle_timeout_s),
        }
    }

    /// Fill the request's unset generation options from these defaults.
    pub fn apply(&self, req: &mut ChatRequest) {
        req.max_tokens = req.max_tokens.or(self.max_tokens);
        req.temperature = req.temperature.or(self.temperature);
        req.top_p = req.top_p.or(self.top_p);
        if req.stop.is_empty() {
            req.stop = self.stop.clone().unwrap_or_default();
        }
        req.deadline = req
            .deadline
            .or(self.deadline_s.map(Duration::from_secs_f64));
        req.idle_timeout = req
            .idle_timeout
            .or(self.idle_timeout_s.map(Duration::from_secs_f64));
    }

    fn check(&self) -> Result<(), String> {
        for (name, v) in [
            ("deadline_s", self.deadline_s),
            ("idle_timeout_s", self.idle_timeout_s),
        ] {
            if let Some(v) = v
                && !(v.is_finite() && v > 0.0)
            {
                return Err(format!("`{name}` must be a positive number of seconds"));
            }
        }
        if self.max_tokens == Some(0) {
            return Err("`max_tokens` must be at least 1".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProtocolKind {
    OpenaiResponses,
    AnthropicMessages,
    ChatCompletions,
}

impl ProtocolKind {
    pub const ALL: [ProtocolKind; 3] = [
        ProtocolKind::OpenaiResponses,
        ProtocolKind::AnthropicMessages,
        ProtocolKind::ChatCompletions,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ProtocolKind::OpenaiResponses => "openai-responses",
            ProtocolKind::AnthropicMessages => "anthropic-messages",
            ProtocolKind::ChatCompletions => "chat-completions",
        }
    }
}

impl FromStr for ProtocolKind {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        ProtocolKind::ALL
            .into_iter()
            .find(|p| p.as_str() == s)
            .ok_or(())
    }
}

impl fmt::Display for ProtocolKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where a provider's API key comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeySource {
    /// OS secret store, service `little-helper`, this account.
    Keychain(String),
    /// Environment variable.
    Env(String),
    /// OAuth sign-in (`oauth:chatgpt`): the access token of a registered token source.
    OAuth(String),
    None,
}

impl FromStr for KeySource {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        if s == "none" {
            return Ok(KeySource::None);
        }
        match s.split_once(':') {
            Some(("keychain", a)) if !a.is_empty() => Ok(KeySource::Keychain(a.to_string())),
            Some(("env", v)) if !v.is_empty() => Ok(KeySource::Env(v.to_string())),
            Some(("oauth", n)) if !n.is_empty() => Ok(KeySource::OAuth(n.to_string())),
            _ => Err(()),
        }
    }
}

impl fmt::Display for KeySource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeySource::Keychain(a) => write!(f, "keychain:{a}"),
            KeySource::Env(v) => write!(f, "env:{v}"),
            KeySource::OAuth(n) => write!(f, "oauth:{n}"),
            KeySource::None => f.write_str("none"),
        }
    }
}

impl KeySource {
    /// How the user provides a missing key.
    pub fn hint(&self) -> String {
        match self {
            KeySource::Keychain(a) => format!("set it with `lh secret set {a}`"),
            KeySource::Env(v) => format!("export {v}=<key>"),
            KeySource::OAuth(n) => format!("sign in with `lh login {n}`"),
            KeySource::None => String::new(),
        }
    }
}

/// One provider: a vendor endpoint speaking one wire protocol.
#[derive(Debug, Clone, PartialEq)]
pub struct ProviderConfig {
    pub id: String,
    pub protocol: ProtocolKind,
    pub base_url: String,
    pub key: KeySource,
    /// Known model ids (informational: any model id is accepted in an address).
    pub models: Vec<String>,
    pub idle_timeout: Duration,
    /// Extra HTTP headers sent with every request (e.g. OpenRouter attribution).
    pub headers: BTreeMap<String, String>,
    /// "Sign in with ChatGPT" plan usage (spec: chatgpt-signin): request policy, completion
    /// check, SIWC error codes and the account-specific model catalog.
    pub siwc: bool,
    /// The provider runs on this machine (Ollama, a local server): private memory facts may be
    /// sent to it (spec: memory-facts, "Private facts stay local"). Default false.
    pub local: bool,
    /// Reasoning default per model id (`*` for every other model), used when a request does not
    /// set [`crate::ChatRequest::reasoning`] (spec: model-providers, "Reasoning control").
    pub reasoning: BTreeMap<String, Reasoning>,
    /// Generation defaults per model id (`*` for every other model), field by field under the
    /// request's own values (spec: model-providers, "Generation defaults per model").
    pub generation: BTreeMap<String, GenerationDefaults>,
}

impl ProviderConfig {
    pub fn new(id: &str, protocol: ProtocolKind, base_url: &str) -> ProviderConfig {
        ProviderConfig {
            id: id.to_string(),
            protocol,
            base_url: base_url.to_string(),
            key: KeySource::Keychain(id.to_string()),
            models: Vec::new(),
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
            headers: BTreeMap::new(),
            siwc: false,
            local: false,
            reasoning: BTreeMap::new(),
            generation: BTreeMap::new(),
        }
    }

    /// The generation defaults for `model`: its own entry over `*`, field by field.
    pub fn generation_for(&self, model: &str) -> GenerationDefaults {
        let any = self.generation.get("*").cloned().unwrap_or_default();
        match self.generation.get(model) {
            Some(g) => g.or(&any),
            None => any,
        }
    }

    /// The configured reasoning default for `model`: its own entry, else `*`, else none.
    pub fn reasoning_for(&self, model: &str) -> Option<Reasoning> {
        self.reasoning
            .get(model)
            .or_else(|| self.reasoning.get("*"))
            .copied()
    }

    fn with_models(mut self, models: &[&str]) -> ProviderConfig {
        self.models = models.iter().map(|m| m.to_string()).collect();
        self
    }
}

/// `ollama` preset defaults for every model (`generation."*"`).
pub const OLLAMA_MAX_TOKENS: u32 = 4096;
pub const OLLAMA_DEADLINE: Duration = Duration::from_secs(300);
pub const OLLAMA_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

/// Built-in presets. Model lists are examples taken from the providers' docs, not a whitelist.
pub fn presets() -> Vec<ProviderConfig> {
    let mut ollama = ProviderConfig::new(
        "ollama",
        ProtocolKind::ChatCompletions,
        "http://127.0.0.1:11434/v1",
    );
    ollama.key = KeySource::None;
    ollama.local = true;
    // Local runners can stall or loop (ADR 0003: a qwen3.5:4b MLX request ran 852 s); bound
    // every call. Callers that need a short answer (temporal fallback) set tighter values.
    ollama.generation.insert(
        "*".into(),
        GenerationDefaults {
            max_tokens: Some(OLLAMA_MAX_TOKENS),
            deadline_s: Some(OLLAMA_DEADLINE.as_secs_f64()),
            idle_timeout_s: Some(OLLAMA_IDLE_TIMEOUT.as_secs_f64()),
            ..GenerationDefaults::default()
        },
    );
    let mut openrouter = ProviderConfig::new(
        "openrouter",
        ProtocolKind::ChatCompletions,
        "https://openrouter.ai/api/v1",
    )
    .with_models(&["anthropic/claude-opus-5-5", "openai/gpt-6.2-astra"]);
    openrouter
        .headers
        .insert("X-OpenRouter-Title".into(), "Little Helper".into());
    // ChatGPT plan usage: models come from the signed-in account's catalog (`lh models`).
    let mut chatgpt = ProviderConfig::new(
        "chatgpt",
        ProtocolKind::OpenaiResponses,
        "https://api.openai.com/v1",
    );
    chatgpt.key = KeySource::OAuth("chatgpt".into());
    chatgpt.siwc = true;
    vec![
        ProviderConfig::new(
            "openai",
            ProtocolKind::OpenaiResponses,
            "https://api.openai.com/v1",
        )
        .with_models(&["gpt-6.2-astra"]),
        ProviderConfig::new(
            "kimi",
            ProtocolKind::ChatCompletions,
            "https://api.moonshot.ai/v1",
        )
        .with_models(&["kimi-k3.1-pro", "kimi-k3"]),
        ProviderConfig::new(
            "anthropic",
            ProtocolKind::AnthropicMessages,
            "https://api.anthropic.com",
        )
        .with_models(&["claude-opus-5-5"]),
        openrouter,
        ollama,
        chatgpt,
    ]
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{file}: {source}")]
    Read {
        file: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{file}: {message}")]
    Syntax { file: PathBuf, message: String },
    #[error("{file}: provider `{provider}`: {message}")]
    Provider {
        file: PathBuf,
        provider: String,
        message: String,
    },
}

/// One entry of `providers.yaml`; all fields optional so presets can be overridden field-wise.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    protocol: Option<String>,
    base_url: Option<String>,
    key: Option<String>,
    models: Option<Vec<String>>,
    idle_timeout_s: Option<u64>,
    headers: Option<BTreeMap<String, String>>,
    local: Option<bool>,
    reasoning: Option<BTreeMap<String, Reasoning>>,
    generation: Option<BTreeMap<String, GenerationDefaults>>,
}

/// All configured providers, by id.
#[derive(Debug, Clone, PartialEq)]
pub struct Registry {
    providers: BTreeMap<String, ProviderConfig>,
}

impl Default for Registry {
    fn default() -> Self {
        Registry::presets()
    }
}

impl Registry {
    pub fn empty() -> Registry {
        Registry {
            providers: BTreeMap::new(),
        }
    }

    pub fn presets() -> Registry {
        let mut r = Registry::empty();
        for p in presets() {
            r.insert(p);
        }
        r
    }

    /// Presets merged with `<config_dir>/providers.yaml` when that file exists.
    pub fn load(config_dir: &Path) -> Result<Registry, ConfigError> {
        let file = config_dir.join(FILE_NAME);
        match std::fs::read_to_string(&file) {
            Ok(text) => Registry::presets().merge_yaml(&text, &file),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Registry::presets()),
            Err(source) => Err(ConfigError::Read { file, source }),
        }
    }

    /// Apply a `providers.yaml` text on top of this registry. `file` is used in error messages.
    pub fn merge_yaml(mut self, text: &str, file: &Path) -> Result<Registry, ConfigError> {
        let syntax = |e: serde_norway::Error| ConfigError::Syntax {
            file: file.to_path_buf(),
            message: e.to_string(),
        };
        let entries: Option<BTreeMap<String, serde_norway::Value>> =
            serde_norway::from_str(text).map_err(syntax)?;
        for (id, value) in entries.unwrap_or_default() {
            let bad = |message: String| ConfigError::Provider {
                file: file.to_path_buf(),
                provider: id.clone(),
                message,
            };
            let entry: Entry = if value.is_null() {
                Entry::default()
            } else {
                serde_norway::from_value(value).map_err(|e| bad(e.to_string()))?
            };
            let protocol = match &entry.protocol {
                Some(s) => Some(s.parse::<ProtocolKind>().map_err(|()| {
                    bad(format!(
                        "unknown protocol `{s}` (expected one of: {})",
                        ProtocolKind::ALL.map(|p| p.as_str()).join(", ")
                    ))
                })?),
                None => None,
            };
            let key = match &entry.key {
                Some(s) => Some(s.parse::<KeySource>().map_err(|()| {
                    bad(format!(
                        "invalid key source `{s}` (expected keychain:<account>, env:<VAR>, oauth:<name> or none)"
                    ))
                })?),
                None => None,
            };
            let mut p = match self.providers.remove(&id) {
                Some(p) => p,
                None => {
                    let (Some(protocol), Some(base_url)) = (protocol, &entry.base_url) else {
                        return Err(bad(
                            "a new provider needs `protocol` and `base_url`".to_string()
                        ));
                    };
                    ProviderConfig::new(&id, protocol, base_url)
                }
            };
            if let Some(v) = protocol {
                p.protocol = v;
            }
            if let Some(v) = entry.base_url {
                p.base_url = v;
            }
            if let Some(v) = key {
                p.key = v;
            }
            if let Some(v) = entry.models {
                p.models = v;
            }
            if let Some(v) = entry.headers {
                p.headers.extend(v);
            }
            if let Some(v) = entry.local {
                p.local = v;
            }
            if let Some(v) = entry.reasoning {
                p.reasoning.extend(v);
            }
            if let Some(v) = entry.generation {
                for (model, g) in v {
                    g.check()
                        .map_err(|m| bad(format!("generation `{model}`: {m}")))?;
                    // field by field over the preset's entry for the same model
                    let merged = match p.generation.get(&model) {
                        Some(old) => g.or(old),
                        None => g,
                    };
                    p.generation.insert(model, merged);
                }
            }
            if let Some(v) = entry.idle_timeout_s {
                p.idle_timeout = Duration::from_secs(v);
            }
            self.insert(p);
        }
        Ok(self)
    }

    pub fn insert(&mut self, p: ProviderConfig) {
        self.providers.insert(p.id.clone(), p);
    }

    pub fn get(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.get(id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut ProviderConfig> {
        self.providers.get_mut(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &ProviderConfig> {
        self.providers.values()
    }

    /// Resolve `<provider>/<model>` to the provider and the model id.
    pub fn resolve<'a>(
        &'a self,
        address: &'a str,
    ) -> Result<(&'a ProviderConfig, &'a str), ModelError> {
        let (provider, model) = parse_address(address)?;
        let p = self.get(provider).ok_or_else(|| {
            ModelError::new(
                ErrorKind::InvalidRequest,
                format!(
                    "unknown provider `{provider}` in model address `{address}` (configured: {})",
                    self.providers
                        .keys()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
        })?;
        Ok((p, model))
    }
}

/// Split `<provider>/<model>` at the first `/`; the model id may itself contain `/`.
pub fn parse_address(address: &str) -> Result<(&str, &str), ModelError> {
    match address.split_once('/') {
        Some((p, m)) if !p.is_empty() && !m.is_empty() => Ok((p, m)),
        _ => Err(ModelError::new(
            ErrorKind::InvalidRequest,
            format!("model address `{address}` must look like <provider>/<model>"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yaml(text: &str) -> Result<Registry, ConfigError> {
        Registry::presets().merge_yaml(text, Path::new("/cfg/providers.yaml"))
    }

    #[test]
    fn presets_match_spec() {
        let r = Registry::presets();
        let p = |id: &str| r.get(id).unwrap().clone();
        assert_eq!(p("openai").protocol, ProtocolKind::OpenaiResponses);
        assert_eq!(p("openai").base_url, "https://api.openai.com/v1");
        assert_eq!(p("kimi").protocol, ProtocolKind::ChatCompletions);
        assert_eq!(p("kimi").base_url, "https://api.moonshot.ai/v1");
        assert_eq!(p("anthropic").protocol, ProtocolKind::AnthropicMessages);
        assert_eq!(p("anthropic").base_url, "https://api.anthropic.com");
        assert_eq!(p("ollama").base_url, "http://127.0.0.1:11434/v1");
        assert_eq!(p("ollama").key, KeySource::None);
        assert_eq!(p("openai").key, KeySource::Keychain("openai".into()));
        assert_eq!(p("kimi").idle_timeout, DEFAULT_IDLE_TIMEOUT);
        assert_eq!(p("chatgpt").protocol, ProtocolKind::OpenaiResponses);
        assert_eq!(p("chatgpt").base_url, "https://api.openai.com/v1");
        assert_eq!(p("chatgpt").key, KeySource::OAuth("chatgpt".into()));
        assert!(p("chatgpt").siwc && !p("openai").siwc);
        assert_eq!(p("openrouter").protocol, ProtocolKind::ChatCompletions);
        assert_eq!(p("openrouter").base_url, "https://openrouter.ai/api/v1");
        assert_eq!(
            p("openrouter").key,
            KeySource::Keychain("openrouter".into())
        );
        assert_eq!(
            p("openrouter")
                .headers
                .get("X-OpenRouter-Title")
                .map(String::as_str),
            Some("Little Helper")
        );
    }

    #[test]
    fn override_a_presets_protocol() {
        let r =
            yaml("kimi:\n  protocol: openai-responses\n  base_url: https://api.moonshot.ai/v1\n")
                .unwrap();
        let kimi = r.get("kimi").unwrap();
        let preset = Registry::presets().get("kimi").unwrap().clone();
        assert_eq!(kimi.protocol, ProtocolKind::OpenaiResponses);
        assert_eq!(kimi.base_url, preset.base_url);
        assert_eq!(kimi.key, preset.key);
        assert_eq!(kimi.models, preset.models);
        assert_eq!(kimi.idle_timeout, preset.idle_timeout);
        // other presets untouched
        assert_eq!(r.get("openai"), Registry::presets().get("openai"));
    }

    #[test]
    fn invalid_configuration() {
        let e = yaml("kimi:\n  protocol: grpc-magic\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("/cfg/providers.yaml"), "{e}");
        assert!(e.contains("kimi"), "{e}");
        assert!(e.contains("grpc-magic"), "{e}");
    }

    #[test]
    fn new_provider_and_key_sources() {
        let r = yaml(
            "local:\n  protocol: chat-completions\n  base_url: http://127.0.0.1:8080/v1\n  key: env:LOCAL_KEY\n  models: [a, b]\n  idle_timeout_s: 5\nopenai:\n  key: none\n",
        )
        .unwrap();
        let l = r.get("local").unwrap();
        assert!(!l.local, "providers are not local unless marked");
        assert!(r.get("ollama").unwrap().local);
        assert_eq!(l.key, KeySource::Env("LOCAL_KEY".into()));
        assert_eq!(l.models, ["a", "b"]);
        assert_eq!(l.idle_timeout, Duration::from_secs(5));
        assert_eq!(r.get("openai").unwrap().key, KeySource::None);
        assert!(yaml("x:\n  base_url: http://h\n").is_err());
        assert!(yaml("openai:\n  key: vault:openai\n").is_err());
        assert!(yaml("openai:\n  colour: red\n").is_err());
        assert_eq!(yaml("").unwrap(), Registry::presets());
    }

    #[test]
    fn model_id_containing_a_slash() {
        let r = Registry::presets();
        let (p, m) = r.resolve("openrouter/anthropic/claude-x").unwrap();
        assert_eq!(p.id, "openrouter");
        assert_eq!(m, "anthropic/claude-x");
    }

    #[test]
    fn headers_merge_key_by_key() {
        let r = yaml("openrouter:\n  headers: {HTTP-Referer: https://example.invalid}\n").unwrap();
        let h = &r.get("openrouter").unwrap().headers;
        assert_eq!(h.len(), 2);
        assert_eq!(h["X-OpenRouter-Title"], "Little Helper");
    }

    #[test]
    fn unknown_model_address() {
        let r = Registry::presets();
        let e = r.resolve("nope/model-x").unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidRequest);
        assert!(e.message.contains("`nope`"), "{e}");
        assert_eq!(
            parse_address("bad").unwrap_err().kind,
            ErrorKind::InvalidRequest
        );
        let (p, m) = r.resolve("ollama/library/qwen:4b").unwrap();
        assert_eq!((p.id.as_str(), m), ("ollama", "library/qwen:4b"));
    }

    #[test]
    fn load_reads_file_from_config_dir() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Registry::load(dir.path()).unwrap(), Registry::presets());
        std::fs::write(dir.path().join(FILE_NAME), "kimi:\n  protocol: bogus\n").unwrap();
        let e = Registry::load(dir.path()).unwrap_err().to_string();
        assert!(e.contains(dir.path().to_str().unwrap()), "{e}");
    }
}
