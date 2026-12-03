//! daemon-models scenarios: `GET /v1/models`, `GET`/`PATCH /v1/settings`.

use crate::common;

use std::sync::Arc;

use lh_platform::secrets::MemoryStore;
use lh_proto::{KeyState, ModelList, SettingsView};

/// A real model client over the presets with an empty secret store and no environment keys.
fn offline_client() -> Arc<dyn lhd::ModelClient> {
    lh_models::init_tls();
    Arc::new(
        lh_models::Client::new(lh_models::Registry::presets(), Arc::new(MemoryStore::new()))
            .with_env(|_| None),
    )
}

/// daemon-models "Missing key shown".
#[tokio::test]
async fn missing_key_shown() {
    let (_, calls) = common::fake_model();
    let h = common::start_full(
        tempfile::tempdir().unwrap(),
        common::test_tools,
        offline_client(),
        calls,
    )
    .await;
    let r = h.get("/v1/models").send().await.unwrap();
    assert_eq!(r.status(), 200);
    let raw: serde_json::Value = r.json().await.unwrap();
    let list: ModelList = serde_json::from_value(raw.clone()).unwrap();
    let openai = list.providers.iter().find(|p| p.id == "openai").unwrap();
    assert_eq!(openai.key, KeyState::Missing);
    assert_eq!(openai.protocol, "openai-responses");
    let chatgpt = list.providers.iter().find(|p| p.id == "chatgpt").unwrap();
    assert_eq!(chatgpt.key, KeyState::SignedOut);
    assert!(chatgpt.catalog.is_none());
    let ollama = list.providers.iter().find(|p| p.id == "ollama").unwrap();
    assert_eq!(ollama.key, KeyState::NotNeeded);
    // no secret-looking fields at all
    let o = raw["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "openai")
        .unwrap();
    let mut keys: Vec<&str> = o.as_object().unwrap().keys().map(|k| k.as_str()).collect();
    keys.sort();
    assert_eq!(keys, ["id", "key", "models", "protocol"]);
    assert_eq!(o["key"], "missing");
}

/// daemon-models "Change default model".
#[tokio::test]
async fn change_default_model() {
    let h = common::start().await;
    let r = h
        .http
        .patch(h.url("/v1/settings"))
        .bearer_auth(&h.token)
        .json(&serde_json::json!({"default_model": "chatgpt/gpt-6-luna"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let v: SettingsView = r.json().await.unwrap();
    assert_eq!(v.default_model.as_deref(), Some("chatgpt/gpt-6-luna"));
    let text = std::fs::read_to_string(h.config().join("settings.yaml")).unwrap();
    assert!(
        text.contains("default_model: \"chatgpt/gpt-6-luna\""),
        "{text}"
    );
    let got: SettingsView = h
        .get("/v1/settings")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(got.default_model.as_deref(), Some("chatgpt/gpt-6-luna"));
    // the next message without a model uses it
    let t = h.create().await;
    h.say(&t.id, "hi", None).await;
    let c = h.calls.next().await;
    assert_eq!(c.req.model, "chatgpt/gpt-6-luna");
    c.answer(&["ok"]);
}

/// daemon-models "Unknown provider rejected".
#[tokio::test]
async fn unknown_provider_rejected() {
    let h = common::start().await;
    let path = h.config().join("settings.yaml");
    std::fs::create_dir_all(h.config()).unwrap();
    std::fs::write(&path, "default_model: fake/m # mine\n").unwrap();
    for bad in ["nope/x", "chatgpt", "/x", "chatgpt/"] {
        let r = h
            .http
            .patch(h.url("/v1/settings"))
            .bearer_auth(&h.token)
            .json(&serde_json::json!({ "default_model": bad }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 400, "{bad}");
        let e: lh_proto::ApiError = r.json().await.unwrap();
        assert_eq!(e.error.code, "invalid_request");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "default_model: fake/m # mine\n"
        );
    }
    // without a token the endpoints are closed
    let r = h.http.get(h.url("/v1/settings")).send().await.unwrap();
    assert_eq!(r.status(), 401);
}
