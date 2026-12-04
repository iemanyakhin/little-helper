//! API compatibility between clients and the daemon (spec: daemon-health, "Feature list";
//! change add-api-compat-check).
//!
//! The daemon lists the feature groups it serves in `GET /v1/health`; the list is derived from
//! the routers it merges (lhd `router()`), and an lhd test checks it equals [`FEATURES`].
//! A client of the same build compares the two: a feature in [`FEATURES`] that the daemon does
//! not list means the running service is older than the client (`lh service update`).

use crate::{API_VERSION, ApiError, Health};

/// Feature groups a daemon of this build serves, in the order lhd merges them.
pub const FEATURES: &[&str] = &[
    BACKUP,
    CALENDAR,
    INBOX,
    CLARIFY,
    TASKS,
    GOALS,
    BRIEFS,
    TELEGRAM,
    TELEGRAM_CHAT,
    REVIEWS,
    REMINDERS,
    WORKSPACES,
    FILES,
    SKILLS,
    MCP_CLIENT,
    ROUTING,
    CODE,
    PEOPLE,
    COMPOSER,
    SECRETS,
    SECRET_VAULT,
    SEARCH_ALL,
    CHATGPT_LOGIN,
    THREAD_ORGANIZATION,
    UNDO,
    SPEECH,
    VOICE_INPUT,
    NEURAL_VOICES,
    PLAN,
    FLOWS,
];

pub const BACKUP: &str = "backup";
pub const CALENDAR: &str = "calendar";
pub const INBOX: &str = "inbox";
pub const CLARIFY: &str = "clarify";
pub const TASKS: &str = "tasks";
pub const GOALS: &str = "goals";
pub const BRIEFS: &str = "briefs";
pub const TELEGRAM: &str = "telegram";
/// Chatting with the agent in Telegram (no route of its own: comes with the bot).
pub const TELEGRAM_CHAT: &str = "telegram_chat";
pub const REVIEWS: &str = "reviews";
pub const REMINDERS: &str = "reminders";
/// Workspace projects and templates (`/v1/workspaces`, `/v1/templates`).
pub const WORKSPACES: &str = "workspaces";
/// File index and document search (`/v1/index`, `/v1/search`; change add-file-index).
pub const FILES: &str = "files";
/// Skills (`/v1/skills`; change add-skills-registry).
pub const SKILLS: &str = "skills";
/// MCP servers the agent uses (`/v1/mcp/servers`; change add-mcp-client).
pub const MCP_CLIENT: &str = "mcp_client";
/// Model routing and budgets (`/v1/routing`, `/v1/route/explain`; change add-model-routing).
pub const ROUTING: &str = "routing";
/// Code tasks through the Codex app-server (`/v1/code/jobs`; change add-codex-executor).
pub const CODE: &str = "code";
/// People: typed entities, interactions, capture (`/v1/people`; change add-people-v0).
pub const PEOPLE: &str = "people";
pub const COMPOSER: &str = "composer";
/// `GET /v1/search/all` (change unified-command-search).
pub const SEARCH_ALL: &str = "search_all";
pub const SECRETS: &str = "secrets";
/// ChatGPT sign-in started by a client, run by the daemon (`/v1/auth/chatgpt`; change
/// add-onboarding-wizard).
pub const CHATGPT_LOGIN: &str = "chatgpt_login";
/// Pin, archive, soft delete and restore of threads, `GET /v1/threads/changes` (change
/// add-chat-organization).
pub const THREAD_ORGANIZATION: &str = "thread_organization";
/// `GET /v1/undo`, `POST /v1/undo/{id}`, project grants (change undoable-actions).
pub const UNDO: &str = "undo";
/// Reading text aloud on request, `/v1/speech*` (change add-tts).
pub const SPEECH: &str = "speech";
/// All secrets in one OS store item, `GET /v1/secret-store` (change keychain-single-item-vault).
pub const SECRET_VAULT: &str = "secret_vault";
/// Speech recognition `POST /v1/stt`, `GET|POST /v1/stt/model` (change add-voice-input).
pub const VOICE_INPUT: &str = "voice_input";
/// Downloadable neural voices (Piper), `POST /v1/speech/voices/download` (change
/// simplify-voice-ux).
pub const NEURAL_VOICES: &str = "neural_voices";

/// The plan of a project or goal, `/v1/plan*` (change add-gantt).
pub const PLAN: &str = "plan";
/// Flows of a period for reflection, `/v1/flows*` (change add-reflection-sankey).
pub const FLOWS: &str = "flows";

/// Error code clients use when the daemon lacks what they need.
pub const OUTDATED_CODE: &str = "service_outdated";

/// The command that replaces the running service with the current build.
pub const UPDATE_COMMAND: &str = "lh service update";

/// What a client of this build needs and the daemon behind `health` lacks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Compat {
    /// The daemon's API is older than [`API_VERSION`].
    pub old_api: bool,
    /// Entries of [`FEATURES`] the daemon does not list, in [`FEATURES`] order.
    pub missing: Vec<String>,
}

impl Compat {
    /// Compare a health answer with this build.
    pub fn check(health: &Health) -> Compat {
        Compat {
            old_api: health.api < API_VERSION,
            missing: FEATURES
                .iter()
                .filter(|f| !health.features.iter().any(|h| h == *f))
                .map(|f| f.to_string())
                .collect(),
        }
    }

    /// The running service is older than this build.
    pub fn outdated(&self) -> bool {
        self.old_api || !self.missing.is_empty()
    }
}

/// The daemon has no such route (its fallback answer): with a client of the same build that
/// means the service is older than the client.
pub fn is_unknown_route(e: &ApiError) -> bool {
    e.error.code == "not_found" && e.error.message == UNKNOWN_ROUTE
}

/// Message of the daemon's fallback 404.
pub const UNKNOWN_ROUTE: &str = "unknown route";

#[cfg(test)]
mod tests {
    use super::*;

    fn health(api: u32, features: &[&str]) -> Health {
        Health {
            status: "ok".into(),
            version: "0.1.0".into(),
            api,
            os: "macos".into(),
            uptime_s: 1,
            features: features.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// daemon-health "Health from an older daemon": no `features` field → everything missing.
    #[test]
    fn health_from_an_older_daemon() {
        let h: Health = serde_json::from_str(
            r#"{"status":"ok","version":"0.1.0","api":1,"os":"macos","uptime_s":5}"#,
        )
        .unwrap();
        let c = Compat::check(&h);
        assert!(c.old_api);
        assert!(c.outdated());
        assert_eq!(c.missing.len(), FEATURES.len());
    }

    #[test]
    fn current_daemon_is_compatible() {
        let c = Compat::check(&health(API_VERSION, FEATURES));
        assert!(!c.outdated(), "{c:?}");
    }

    #[test]
    fn missing_features_in_catalog_order() {
        let have: Vec<&str> = FEATURES
            .iter()
            .copied()
            .filter(|f| *f != WORKSPACES && *f != GOALS)
            .collect();
        let c = Compat::check(&health(API_VERSION, &have));
        assert_eq!(c.missing, vec![GOALS.to_string(), WORKSPACES.to_string()]);
        assert!(!c.old_api);
        assert!(c.outdated());
    }

    #[test]
    fn unknown_route_is_recognized() {
        assert!(is_unknown_route(&ApiError::new("not_found", UNKNOWN_ROUTE)));
        assert!(!is_unknown_route(&ApiError::new(
            "not_found",
            "no such goal"
        )));
    }
}
