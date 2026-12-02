use std::fs;
use std::path::Path;

fn main() {
    ensure_frontend();
    // App commands are listed so that capabilities can grant exactly these (design §5).
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(lh_desktop_commands::COMMANDS)),
    )
    .expect("tauri build");
}

mod lh_desktop_commands {
    include!("src/commands.list.rs");
}

/// The app embeds `../ui/dist`, built by `npm run build` in `apps/desktop/ui`
/// (add-design-system). When it has not been built (a plain `cargo build` or
/// `cargo test` without Node), write a placeholder that opens the legacy screens,
/// so the Rust build never depends on the JS toolchain. A placeholder is marked
/// and refreshed on every build; a real build is never touched.
fn ensure_frontend() {
    let ui = Path::new("../ui");
    let dist = ui.join("dist");
    let marker = dist.join(".placeholder");
    println!("cargo:rerun-if-changed=../ui/dist");
    println!("cargo:rerun-if-changed=../ui/public/legacy");
    if dist.join("index.html").exists() && !marker.exists() {
        return;
    }
    let legacy_src = ui.join("public").join("legacy");
    let legacy_dst = dist.join("legacy");
    fs::create_dir_all(&legacy_dst).expect("create ui/dist/legacy");
    for entry in fs::read_dir(&legacy_src).expect("read ui/public/legacy") {
        let entry = entry.expect("legacy entry");
        if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            fs::copy(entry.path(), legacy_dst.join(entry.file_name())).expect("copy legacy file");
        }
    }
    fs::write(
        dist.join("index.html"),
        "<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"refresh\" content=\"0; url=legacy/index.html\">\
         <title>Little Helper</title></head><body>\
         <p>Новый интерфейс не собран (npm run build в apps/desktop/ui). \
         <a href=\"legacy/index.html\">Открыть текущий интерфейс</a></p></body></html>\n",
    )
    .expect("write placeholder index.html");
    // The quick ask window loads `quick.html`; without the new UI it gets the legacy page.
    fs::write(
        dist.join("quick.html"),
        "<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"refresh\" content=\"0; url=legacy/quick.html\">\
         <title>Little Helper</title></head><body></body></html>\n",
    )
    .expect("write placeholder quick.html");
    fs::write(&marker, "written by apps/desktop/src-tauri/build.rs\n").expect("write marker");
}
