//! `lh doctor`: independent environment checks run concurrently.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lh_proto::{Check, CheckStatus, DoctorReport};

fn check(id: &str, status: CheckStatus, message: impl Into<String>) -> Check {
    Check {
        id: id.into(),
        status,
        message: message.into(),
    }
}

pub async fn run(daemon: &str, json: bool) -> ExitCode {
    let ollama = std::env::var("LH_OLLAMA_URL").unwrap_or_else(|_| "http://127.0.0.1:11434".into());
    let (model, daemon_check) = tokio::join!(local_model(&ollama), daemon_reachable(daemon));
    let report = DoctorReport::new(vec![
        os(),
        data_dir(),
        git(),
        model,
        office(),
        sandbox(),
        daemon_check,
    ]);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("serialize report")
        );
    } else {
        for c in &report.checks {
            let tag = match c.status {
                CheckStatus::Ok => "ok  ",
                CheckStatus::Warn => "warn",
                CheckStatus::Fail => "FAIL",
            };
            println!("[{tag}] {:<12} {}", c.id, c.message);
        }
    }
    if report.ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn os() -> Check {
    check(
        "os",
        CheckStatus::Ok,
        format!("{} {}", lh_core::os_name(), std::env::consts::ARCH),
    )
}

fn data_dir() -> Check {
    let paths = lh_platform::paths::current();
    match lh_platform::paths::ensure_dir(&paths.data) {
        Ok(()) => check(
            "data_dir",
            CheckStatus::Ok,
            paths.data.display().to_string(),
        ),
        Err(e) => check("data_dir", CheckStatus::Fail, e.to_string()),
    }
}

/// Find an executable on PATH.
fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

fn git() -> Check {
    match which("git") {
        Some(p) => check("git", CheckStatus::Ok, p.display().to_string()),
        None => check(
            "git",
            CheckStatus::Fail,
            "git not found on PATH; install git",
        ),
    }
}

fn office() -> Check {
    let mac_app = PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice");
    let found = which("soffice").or_else(|| is_executable(&mac_app).then_some(mac_app));
    match found {
        Some(p) => check(
            "office",
            CheckStatus::Ok,
            format!("LibreOffice: {}", p.display()),
        ),
        None => check(
            "office",
            CheckStatus::Warn,
            "LibreOffice (soffice) not found; office previews will be unavailable",
        ),
    }
}

/// OS sandbox for `shell_run` (spec: platform-sandbox, "Availability probe").
fn sandbox() -> Check {
    match lh_platform::sandbox::probe() {
        Ok(m) => check("sandbox", CheckStatus::Ok, m.name()),
        Err(e) => check("sandbox", CheckStatus::Warn, e.message),
    }
}

#[derive(serde::Deserialize)]
struct Tags {
    models: Vec<Model>,
}

#[derive(serde::Deserialize)]
struct Model {
    name: String,
}

async fn local_model(base: &str) -> Check {
    let url = format!("{}/api/tags", base.trim_end_matches('/'));
    let res = async {
        crate::http()
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json::<Tags>()
            .await
    };
    match res.await {
        Ok(t) if t.models.is_empty() => check(
            "local_model",
            CheckStatus::Warn,
            format!("{base} reachable but no models installed (e.g. `ollama pull qwen3.5:4b`)"),
        ),
        Ok(t) => {
            let names: Vec<_> = t.models.into_iter().map(|m| m.name).collect();
            check(
                "local_model",
                CheckStatus::Ok,
                format!("{base}: {}", names.join(", ")),
            )
        }
        Err(_) => check(
            "local_model",
            CheckStatus::Warn,
            format!("no local model server at {base}; start Ollama (`ollama serve`)"),
        ),
    }
}

async fn daemon_reachable(base: &str) -> Check {
    match crate::fetch_health(base).await {
        Ok(h) => check(
            "daemon",
            CheckStatus::Ok,
            format!("lhd {} at {base}", h.version),
        ),
        Err(_) => check(
            "daemon",
            CheckStatus::Warn,
            format!("lhd not running at {base}"),
        ),
    }
}
