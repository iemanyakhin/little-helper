// Commands the webview may call (shared by build.rs and the capability file check).
pub const COMMANDS: &[&str] = &[
    "health",
    "install_service",
    "list_threads",
    "get_events",
    "send_message",
    "stop",
    "resolve_approval",
    "list_models",
    "get_settings",
    "set_default_model",
    "follow",
    "unfollow",
    "get_shortcut",
    "set_shortcut",
    "hide_quick",
    "open_in_main",
];
