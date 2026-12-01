fn main() {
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
