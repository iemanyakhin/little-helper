//! `lh secret set|delete|list` (specs: cli-models "Store a secret", daemon-secrets).
//!
//! When the daemon runs, it does the writing: on macOS the Keychain item is then approved for the
//! running `lhd` and `lh` never touches the Keychain (so rebuilding `lh` never prompts). When the
//! daemon is not running, `lh` writes to the local store itself and warns that the daemon may ask
//! for approval on its first read.

use std::io::{IsTerminal, Read};
use std::process::ExitCode;

use clap::Subcommand;
use lh_client::{Daemon, Error as Failure};
use lh_models::{KeySource, Registry};
use lh_platform::secrets::{self, SecretStore};

#[derive(Subcommand)]
pub enum SecretCommand {
    /// Store a secret, read from a hidden prompt or from stdin (never from arguments).
    Set { account: String },
    /// Delete a secret.
    #[command(visible_alias = "rm")]
    Delete { account: String },
    /// Show which secrets are stored (never their values): the named accounts, or `telegram`
    /// and every `keychain:` account in providers.yaml.
    List {
        accounts: Vec<String>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
}

/// Printed when the daemon is not running and `lh` writes the store itself.
pub const LOCAL_WARNING: &str = "warning: the daemon is not running; writing to the secret store directly \
     (on macOS the daemon will ask for Keychain approval when it first reads this secret; \
     start it with `lh service install` or `lh service restart` and run the command again to avoid that)";

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("error: {msg}");
    ExitCode::from(1)
}

/// The daemon to write through: `None` when no API token is known (it never ran in this data
/// directory, so it cannot be running).
fn daemon(base: &str) -> Option<Daemon> {
    let d = Daemon::from_env(base);
    d.has_token().then_some(d)
}

fn local_store() -> Result<Box<dyn SecretStore>, secrets::SecretError> {
    secrets::default_store()
}

fn read_value(account: &str) -> Result<String, String> {
    let value = if std::io::stdin().is_terminal() {
        rpassword::prompt_password(format!("Value for `{account}` (input hidden): "))
            .map_err(|e| format!("cannot read from terminal: {e}"))?
    } else {
        let mut v = String::new();
        std::io::stdin()
            .read_to_string(&mut v)
            .map_err(|e| format!("cannot read stdin: {e}"))?;
        v
    };
    let value = value.trim().to_string();
    if value.is_empty() {
        return Err("empty value, nothing stored".into());
    }
    Ok(value)
}

pub async fn run(base: &str, cmd: SecretCommand) -> ExitCode {
    match cmd {
        SecretCommand::Set { account } => set(base, &account).await,
        SecretCommand::Delete { account } => delete(base, &account).await,
        SecretCommand::List { accounts, json } => list(base, accounts, json).await,
    }
}

async fn set(base: &str, account: &str) -> ExitCode {
    if !lh_proto::secrets::valid_account(account) {
        return fail(format!("invalid account name `{account}`"));
    }
    let value = match read_value(account) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    if let Some(d) = daemon(base) {
        match d.secret_set(account, &value).await {
            Ok(w) => {
                println!(
                    "stored secret `{account}` through the daemon (service {}, {} store)",
                    secrets::SERVICE,
                    w.store
                );
                return ExitCode::SUCCESS;
            }
            Err(Failure::NotRunning) => {}
            Err(e) => return fail(e),
        }
    }
    eprintln!("{LOCAL_WARNING}");
    let s = match local_store() {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    match s.set(account, &value) {
        Ok(()) => {
            println!(
                "stored secret `{account}` (service {}, {} store)",
                secrets::SERVICE,
                s.kind()
            );
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

fn deleted(account: &str, existed: bool) -> ExitCode {
    if existed {
        println!("deleted secret `{account}`");
    } else {
        println!("no secret `{account}`");
    }
    ExitCode::SUCCESS
}

async fn delete(base: &str, account: &str) -> ExitCode {
    if !lh_proto::secrets::valid_account(account) {
        return fail(format!("invalid account name `{account}`"));
    }
    if let Some(d) = daemon(base) {
        match d.secret_delete(account).await {
            Ok(w) => return deleted(account, w.changed),
            Err(Failure::NotRunning) => {}
            Err(e) => return fail(e),
        }
    }
    eprintln!("{LOCAL_WARNING}");
    let s = match local_store() {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    match s.delete(account) {
        Ok(existed) => deleted(account, existed),
        Err(e) => fail(e),
    }
}

/// `telegram` and the `keychain:` accounts of the configured providers, without duplicates.
pub fn known_accounts(registry: Option<&Registry>) -> Vec<String> {
    let mut out = vec!["telegram".to_string()];
    if let Some(r) = registry {
        for p in r.iter() {
            if let KeySource::Keychain(a) = &p.key
                && !out.contains(a)
            {
                out.push(a.clone());
            }
        }
    }
    out
}

async fn list(base: &str, accounts: Vec<String>, json: bool) -> ExitCode {
    let accounts = if accounts.is_empty() {
        let paths = lh_platform::paths::current();
        known_accounts(Registry::load(&paths.config).ok().as_ref())
    } else {
        accounts
    };
    if let Some(a) = accounts
        .iter()
        .find(|a| !lh_proto::secrets::valid_account(a))
    {
        return fail(format!("invalid account name `{a}`"));
    }
    // Presence through the daemon when it runs (it is the program the store approved);
    // otherwise read the local store and drop the values at once.
    let mut rows: Option<lh_proto::secrets::SecretList> = None;
    if let Some(d) = daemon(base) {
        match d.secret_presence(&accounts).await {
            Ok(l) => rows = Some(l),
            Err(Failure::NotRunning) => {}
            Err(e) => return fail(e),
        }
    }
    let list = match rows {
        Some(l) => l,
        None => {
            eprintln!("note: the daemon is not running; reading the secret store directly");
            let s = match local_store() {
                Ok(s) => s,
                Err(e) => return fail(e),
            };
            lh_proto::secrets::SecretList {
                store: s.kind().to_string(),
                secrets: accounts
                    .into_iter()
                    .map(|account| match s.get(&account) {
                        Ok(v) => lh_proto::secrets::SecretPresence {
                            present: v.is_some_and(|v| !v.is_empty()),
                            account,
                            error: None,
                        },
                        Err(e) => lh_proto::secrets::SecretPresence {
                            account,
                            present: false,
                            error: Some(e.to_string()),
                        },
                    })
                    .collect(),
            }
        }
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&list).expect("json"));
        return ExitCode::SUCCESS;
    }
    let w = list
        .secrets
        .iter()
        .map(|s| s.account.chars().count())
        .max()
        .unwrap_or(0);
    for s in &list.secrets {
        let state = match (&s.error, s.present) {
            (Some(e), _) => format!("unknown ({e})"),
            (None, true) => "stored".to_string(),
            (None, false) => "missing".to_string(),
        };
        println!("{:<w$}  {state}", s.account);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_accounts_without_registry() {
        assert_eq!(known_accounts(None), vec!["telegram"]);
    }
}
