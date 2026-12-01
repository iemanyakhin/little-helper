//! Live fixture recorder (task 6.2). Ignored by default; needs real keys in the OS store:
//! `LH_RECORD=1 cargo test -p lh-models --test record -- --ignored --nocapture`
//! Optional `LH_RECORD_MODELS="openai/gpt-x,kimi/kimi-k3"` picks the models (default: first
//! preset model of each cloud provider with a key). Writes `live_<provider>_<case>.sse`.

mod common;

use common::*;
use futures::StreamExt;
use lh_models::protocol::protocol;
use lh_models::{ChatRequest, Registry, Secret, ToolChoice};
use lh_platform::secrets::{OsStore, SecretStore};

#[tokio::test]
#[ignore = "live network calls with real API keys"]
async fn record_live_fixtures() {
    if std::env::var("LH_RECORD").as_deref() != Ok("1") {
        eprintln!("LH_RECORD!=1, nothing recorded");
        return;
    }
    lh_models::init_tls();
    let reg = Registry::load(&lh_platform::paths::current().config).expect("providers.yaml");
    let store = OsStore::new();
    let models: Vec<String> = match std::env::var("LH_RECORD_MODELS") {
        Ok(v) => v.split(',').map(|s| s.trim().to_string()).collect(),
        Err(_) => ["openai", "kimi", "anthropic", "openrouter"]
            .iter()
            .filter_map(|id| {
                let p = reg.get(id)?;
                Some(format!("{id}/{}", p.models.first()?))
            })
            .collect(),
    };
    let http = reqwest::Client::new();
    for address in models {
        let (p, model) = reg.resolve(&address).expect("address");
        let lh_models::KeySource::Keychain(account) = &p.key else {
            continue;
        };
        let Ok(Some(key)) = store.get(account) else {
            eprintln!("{address}: no key in keychain:{account}, skipped");
            continue;
        };
        let key = Secret::new(key);
        let proto = protocol(p.protocol);
        let tool = ChatRequest {
            tools: vec![time_now_tool()],
            tool_choice: Some(ToolChoice::Tool("time_now".into())),
            ..ChatRequest::user(&address, "Который час в Москве?")
        };
        let schema = ChatRequest {
            response_schema: Some(kind_schema()),
            ..ChatRequest::user(&address, "Ответь JSON: kind = \"weekday\".")
        };
        for (case, req) in [
            ("text", text_request(&address)),
            ("tool_call", tool),
            ("structured", schema),
        ] {
            let h = proto.build(&req, model, p);
            let (name, value) = proto.auth(&key);
            let mut rb = http.post(&h.url).json(&h.body).header(name, value);
            for (k, v) in &h.headers {
                rb = rb.header(k, v);
            }
            let resp = rb.send().await.expect("send");
            let status = resp.status();
            let mut body = Vec::new();
            let mut s = resp.bytes_stream();
            while let Some(c) = s.next().await {
                body.extend_from_slice(&c.expect("chunk"));
            }
            let out = fixture(p.protocol, &format!("live_{}_{case}.sse", p.id));
            std::fs::write(&out, &body).expect("write");
            eprintln!(
                "{address} {case}: HTTP {status}, {} bytes -> {}",
                body.len(),
                out.display()
            );
        }
    }
}
