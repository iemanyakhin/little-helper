//! The desktop copy of the tool names and error texts (`apps/desktop/ui/src/lib/catalog.gen.json`).
//! The UI reads that file; this test fails when it differs from the Rust catalogs. Regenerate
//! with `LH_UPDATE_UI_CATALOG=1 cargo test -p lh-core ui_catalog`.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::{errors, tool_names};

const PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/desktop/ui/src/lib/catalog.gen.json"
);

// Structs and BTreeMaps, not `serde_json::Map`: its key order depends on whether another crate
// of the build turns on `preserve_order` (cargo feature unification).
#[derive(Serialize)]
struct Tool {
    about: &'static str,
    name: &'static str,
}

#[derive(Serialize)]
struct Error {
    hint: &'static str,
    title: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    #[serde(rename = "_comment")]
    comment: &'static str,
    error_aliases: BTreeMap<&'static str, &'static str>,
    errors: BTreeMap<&'static str, Error>,
    tools: BTreeMap<&'static str, Tool>,
    unknown_error: &'static str,
}

fn generate() -> String {
    let c = Catalog {
        comment: "Generated from crates/lh-core (tool_names.rs, errors.rs); do not edit. LH_UPDATE_UI_CATALOG=1 cargo test -p lh-core ui_catalog",
        error_aliases: errors::ALIASES.iter().copied().collect(),
        errors: errors::ERRORS
            .iter()
            .map(|e| {
                (
                    e.code,
                    Error {
                        hint: e.hint_ru,
                        title: e.title_ru,
                    },
                )
            })
            .collect(),
        tools: tool_names::TOOLS
            .iter()
            .map(|t| {
                (
                    t.id,
                    Tool {
                        about: t.about_ru,
                        name: t.ru,
                    },
                )
            })
            .collect(),
        unknown_error: errors::UNKNOWN,
    };
    serde_json::to_string_pretty(&c).expect("json") + "\n"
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
