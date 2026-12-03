//! The desktop copy of the tool names and error texts (`apps/desktop/ui/src/lib/catalog.gen.json`).
//! The UI reads that file; this test fails when it differs from the Rust catalogs. Regenerate
//! with `LH_UPDATE_UI_CATALOG=1 cargo test -p lh-core ui_catalog`.

use serde_json::{Map, Value, json};

use crate::{errors, tool_names};

const PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/desktop/ui/src/lib/catalog.gen.json"
);

fn generate() -> String {
    let mut tools = Map::new();
    for t in tool_names::TOOLS {
        tools.insert(t.id.into(), json!({"name": t.ru, "about": t.about_ru}));
    }
    let mut errs = Map::new();
    for e in errors::ERRORS {
        errs.insert(
            e.code.into(),
            json!({"title": e.title_ru, "hint": e.hint_ru}),
        );
    }
    let aliases: Map<String, Value> = errors::ALIASES
        .iter()
        .map(|(a, c)| (a.to_string(), Value::from(*c)))
        .collect();
    let v = json!({
        "_comment": "Generated from crates/lh-core (tool_names.rs, errors.rs); do not edit. LH_UPDATE_UI_CATALOG=1 cargo test -p lh-core ui_catalog",
        "tools": tools,
        "errors": errs,
        "errorAliases": aliases,
        "unknownError": errors::UNKNOWN,
    });
    serde_json::to_string_pretty(&v).expect("json") + "\n"
}

#[test]
fn ui_catalog_is_up_to_date() {
    let want = generate();
    if std::env::var_os("LH_UPDATE_UI_CATALOG").is_some() {
        std::fs::write(PATH, &want).expect("write the UI catalog");
        return;
    }
    let have = std::fs::read_to_string(PATH).unwrap_or_default();
    assert!(
        have == want,
        "{PATH} is out of date: run LH_UPDATE_UI_CATALOG=1 cargo test -p lh-core ui_catalog"
    );
}
