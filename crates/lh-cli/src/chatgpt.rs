//! `lh login chatgpt`, `lh logout chatgpt`, `lh accounts` (spec: chatgpt-signin).

use std::io::Write as _;
use std::process::ExitCode;
use std::sync::Arc;

use lh_models::auth::chatgpt::oauth::MANAGE_USAGE_URL;
use lh_models::auth::chatgpt::{AuthUrl, ChatgptAuth, Config, LoginOptions};
use lh_platform::secrets::SecretStore;

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("error: {msg}");
    ExitCode::from(1)
}

/// The ChatGPT sign-in state of this host, with `LH_CHATGPT_*` overrides.
pub fn auth(store: Arc<dyn SecretStore>) -> Arc<ChatgptAuth> {
    let paths = lh_platform::paths::current();
    Arc::new(ChatgptAuth::new(Config::from_env(&paths), store))
}

fn auth_from_env() -> Result<Arc<ChatgptAuth>, String> {
    let store = lh_platform::secrets::default_store().map_err(|e| e.to_string())?;
    Ok(auth(Arc::from(store)))
}

pub async fn login(new_account: bool, no_browser: bool, account: Option<String>) -> ExitCode {
    let a = match auth_from_env() {
        Ok(a) => a,
        Err(e) => return fail(e),
    };
    let opts = LoginOptions {
        new_account,
        account,
    };
    let res = a
        .login(&opts, |u: &AuthUrl| {
            if no_browser {
                println!("Open this URL in your browser to continue with ChatGPT:");
            } else if lh_platform::browser::open(&u.url).is_ok() {
                println!(
                    "Opened your browser to continue with ChatGPT. If it did not open, visit:"
                );
            } else {
                println!("Could not open a browser. Open this URL to continue with ChatGPT:");
            }
            // Never the URL with `id_token_hint` (an ID token must not be printed or logged).
            println!("{}", u.display);
            let _ = std::io::stdout().flush();
            eprintln!(
                "Waiting for the browser to return to {} (up to {} min)...",
                u.redirect_uri,
                a.config().login_timeout.as_secs() / 60
            );
        })
        .await;
    let out = match res {
        Ok(o) => o,
        Err(e) => return fail(e),
    };
    let acc = &out.account;
    println!(
        "Signed in to ChatGPT as {} (account `{}`).",
        acc.email.as_deref().unwrap_or("unknown email"),
        acc.label
    );
    if out.show_plan_notice {
        println!();
        println!("You're using your ChatGPT plan");
        println!(
            "Eligible AI requests in Little Helper (models `chatgpt/...`) use your ChatGPT plan. Manage usage: {MANAGE_USAGE_URL}"
        );
    }
    if !acc.plan_usage {
        println!();
        println!(
            "ChatGPT plan usage was not authorized for this account, so Little Helper will not send requests with it."
        );
        println!(
            "To enable it, run `lh login chatgpt` again and allow ChatGPT plan usage, or use another provider with your own API key."
        );
    }
    ExitCode::SUCCESS
}

pub async fn logout(account: Option<String>) -> ExitCode {
    let a = match auth_from_env() {
        Ok(a) => a,
        Err(e) => return fail(e),
    };
    match a.logout(account.as_deref()).await {
        Err(e) => fail(e),
        Ok(o) => {
            println!(
                "Signed out of ChatGPT account `{}`: local tokens cleared (the registration is kept for the next `lh login chatgpt`).",
                o.account.label
            );
            if o.revoked {
                println!("Remote session revoked.");
            } else {
                println!(
                    "Remote revocation was not confirmed ({}). To be sure, disconnect Little Helper in ChatGPT Settings.",
                    o.detail.as_deref().unwrap_or("unknown reason")
                );
            }
            ExitCode::SUCCESS
        }
    }
}

pub async fn accounts() -> ExitCode {
    let a = match auth_from_env() {
        Ok(a) => a,
        Err(e) => return fail(e),
    };
    let acc = match a.accounts() {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    if acc.chatgpt.is_empty() {
        println!("No ChatGPT accounts. Sign in with `lh login chatgpt`.");
        return ExitCode::SUCCESS;
    }
    let active = acc.active.as_deref();
    let width = acc
        .chatgpt
        .iter()
        .map(|x| x.label.chars().count())
        .max()
        .unwrap_or(0);
    for x in &acc.chatgpt {
        let is_active = Some(x.client_id.as_str()) == active;
        println!(
            "{} {:<width$}  {}  plan usage: {:<10}  client {}{}",
            if is_active { "*" } else { " " },
            x.label,
            x.email.as_deref().unwrap_or("-"),
            x.plan_usage_state(),
            x.client_id,
            if is_active { "  (active)" } else { "" },
        );
    }
    ExitCode::SUCCESS
}
