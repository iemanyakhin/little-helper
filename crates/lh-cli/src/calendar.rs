//! `lh calendar list|events|connect|disconnect|sync|watch` (spec: cli-calendar).

use std::io::{BufRead, IsTerminal};
use std::process::ExitCode;

use clap::Subcommand;
use lh_client::{Daemon, Error as Failure};
use lh_proto::calendar::{
    CalendarEvent, CalendarEvents, CalendarIssue, CalendarWatchStatus, NewCalendarAccount,
};

use crate::chat::report;

const CONNECT_HINT: &str = "Connect one: lh calendar connect eventkit (macOS) or lh calendar connect caldav --url URL --user NAME";

#[derive(Subcommand)]
pub enum CalendarCommand {
    /// Connected accounts and their calendars.
    List {
        /// Re-read the calendars from the sources.
        #[arg(long)]
        refresh: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Events by day (default: today).
    Events {
        /// First day (YYYY-MM-DD); default: today.
        #[arg(long)]
        from: Option<String>,
        /// Last day, inclusive (YYYY-MM-DD).
        #[arg(long, conflicts_with = "days")]
        to: Option<String>,
        /// Number of days from `--from`.
        #[arg(long)]
        days: Option<u32>,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Connect a calendar source (read-only).
    Connect {
        #[command(subcommand)]
        source: ConnectSource,
    },
    /// Forget an account: its cached events and its password.
    Disconnect { id: String },
    /// Re-read calendars and the next two weeks now.
    Sync,
    /// Whether the daemon observes Calendar.app changes and how many change notifications it
    /// received. With `--test`: wait until you change an event in Calendar.app.
    Watch {
        /// Wait for a new change notification (exit 0) or the timeout (exit 1).
        #[arg(long)]
        test: bool,
        /// Seconds `--test` waits.
        #[arg(long, default_value_t = 120)]
        timeout: u64,
    },
}

#[derive(Subcommand)]
pub enum ConnectSource {
    /// The calendars of macOS Calendar.app (iCloud, Exchange, Google…). macOS asks once for
    /// access.
    Eventkit,
    /// A CalDAV server (Nextcloud, Fastmail, iCloud with an app password…).
    Caldav {
        /// Server URL (https), e.g. https://caldav.icloud.com/
        #[arg(long)]
        url: String,
        /// User name.
        #[arg(long)]
        user: String,
        /// Account name shown in lists.
        #[arg(long)]
        name: Option<String>,
        /// Read the password from stdin instead of a hidden prompt.
        #[arg(long)]
        password_stdin: bool,
    },
}

pub async fn run(base: &str, cmd: CalendarCommand) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = match cmd {
        CalendarCommand::List { refresh, json } => list(&d, refresh, json).await,
        CalendarCommand::Events {
            from,
            to,
            days,
            json,
        } => events(&d, from, to, days, json).await,
        CalendarCommand::Connect { source } => connect(&d, source).await,
        CalendarCommand::Disconnect { id } => d.calendar_disconnect(&id).await.map(|_| {
            println!("Disconnected {id}; its cached events and password are deleted.");
            ExitCode::SUCCESS
        }),
        CalendarCommand::Watch { test, timeout } => watch(&d, test, timeout).await,
        CalendarCommand::Sync => d.calendar_sync().await.map(|s| {
            for a in &s.accounts {
                println!(
                    "{}  {}  last sync: {}",
                    a.id,
                    a.name,
                    a.last_sync.as_deref().unwrap_or("never")
                );
            }
            warn(&s.issues);
            if s.issues.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }),
    };
    match r {
        Ok(c) => c,
        Err(f) => report(f, d.base()),
    }
}

fn warn(issues: &[CalendarIssue]) {
    for i in issues {
        eprintln!(
            "warning: account {}: [{}] {}",
            i.account_id, i.code, i.message
        );
    }
}

async fn list(d: &Daemon, refresh: bool, json: bool) -> Result<ExitCode, Failure> {
    let accounts = d.calendar_accounts().await?.accounts;
    let cals = d.calendars(refresh).await?;
    if json {
        let v = serde_json::json!({"accounts": accounts, "calendars": cals.calendars, "issues": cals.issues});
        println!("{}", serde_json::to_string_pretty(&v).expect("json"));
        return Ok(ExitCode::SUCCESS);
    }
    if accounts.is_empty() {
        println!("No calendar is connected. {CONNECT_HINT}");
        return Ok(ExitCode::SUCCESS);
    }
    for a in &accounts {
        let mut line = format!("{}  {}  {}", a.id, a.kind, a.name);
        if let Some(u) = &a.username {
            line.push_str(&format!("  ({u})"));
        }
        println!("{line}");
        if let Some(e) = &a.last_error {
            println!("  last error: {e}");
        }
        for c in cals.calendars.iter().filter(|c| c.account_id == a.id) {
            println!("  {}  {}", c.id, c.name);
        }
    }
    warn(&cals.issues);
    Ok(ExitCode::SUCCESS)
}

/// "Wed, 2 Dec 2026" for `YYYY-MM-DD`.
fn heading(day: &str) -> String {
    match day.parse::<jiff::civil::Date>() {
        Ok(d) => d.strftime("%a, %-d %b %Y").to_string(),
        Err(_) => day.to_string(),
    }
}

/// The day an event starts on and its line.
fn line(e: &CalendarEvent) -> (String, String) {
    let day = e.start.get(..10).unwrap_or(&e.start).to_string();
    let when = if e.all_day {
        if e.end != e.start {
            format!("all day → {}", heading(&e.end))
        } else {
            "all day".to_string()
        }
    } else {
        let s = e.start.get(11..16).unwrap_or("");
        let end_day = e.end.get(..10).unwrap_or("");
        let t = e.end.get(11..16).unwrap_or("");
        if end_day == day {
            format!("{s}–{t}")
        } else {
            format!("{s} → {} {t}", heading(end_day))
        }
    };
    // titles and locations can hold newlines (multi-line addresses): keep one event per line
    let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut l = format!("  {when}  {}", one_line(&e.title));
    if let Some(loc) = &e.location {
        l.push_str(&format!(" — {}", one_line(loc)));
    }
    l.push_str(&format!("  [{}]", e.calendar));
    match e.status.as_str() {
        "cancelled" => l.push_str(" (cancelled)"),
        "tentative" => l.push_str(" (tentative)"),
        _ => {}
    }
    (day, l)
}

fn print_events(v: &CalendarEvents) {
    if v.events.is_empty() {
        println!("No events.");
    }
    let mut last = String::new();
    for e in &v.events {
        let (day, l) = line(e);
        if day != last {
            if !last.is_empty() {
                println!();
            }
            println!("{}", heading(&day));
            last = day;
        }
        println!("{l}");
    }
    if v.stale {
        eprintln!("warning: some sources could not be read; showing cached events");
    }
    warn(&v.issues);
}

async fn events(
    d: &Daemon,
    from: Option<String>,
    to: Option<String>,
    days: Option<u32>,
    json: bool,
) -> Result<ExitCode, Failure> {
    if d.calendar_accounts().await?.accounts.is_empty() {
        if json {
            println!("[]");
        } else {
            println!("No calendar is connected. {CONNECT_HINT}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let v = match days {
        Some(0) => {
            eprintln!("error: --days must be at least 1");
            return Ok(ExitCode::from(1));
        }
        Some(n) => d.calendar_events_days(from.as_deref(), n).await?,
        None => d.calendar_events(from.as_deref(), to.as_deref()).await?,
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&v).expect("json"));
    } else {
        print_events(&v);
    }
    Ok(ExitCode::SUCCESS)
}

fn read_password(from_stdin: bool) -> Result<String, String> {
    if from_stdin {
        let mut s = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut s)
            .map_err(|e| format!("cannot read stdin: {e}"))?;
        return Ok(s.trim_end_matches(['\r', '\n']).to_string());
    }
    if !std::io::stdin().is_terminal() {
        return Err("no terminal for the password prompt; use --password-stdin".into());
    }
    rpassword::prompt_password("Password (an app password; input hidden): ")
        .map_err(|e| format!("cannot read the password: {e}"))
}

async fn connect(d: &Daemon, source: ConnectSource) -> Result<ExitCode, Failure> {
    let req = match source {
        ConnectSource::Eventkit => {
            println!(
                "macOS may ask once whether Little Helper (lhd) may access your calendars; answer the dialog."
            );
            NewCalendarAccount {
                kind: "eventkit".into(),
                ..NewCalendarAccount::default()
            }
        }
        ConnectSource::Caldav {
            url,
            user,
            name,
            password_stdin,
        } => {
            let password = match read_password(password_stdin) {
                Ok(p) if !p.is_empty() => p,
                Ok(_) => {
                    eprintln!("error: the password is empty");
                    return Ok(ExitCode::from(1));
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    return Ok(ExitCode::from(1));
                }
            };
            NewCalendarAccount {
                kind: "caldav".into(),
                name,
                url: Some(url),
                username: Some(user),
                password: Some(password),
            }
        }
    };
    let a = d.calendar_connect(&req).await?;
    println!(
        "Connected {} ({}): {}",
        a.account.name, a.account.kind, a.account.id
    );
    if a.calendars.is_empty() {
        println!("No event calendars found.");
    }
    for c in &a.calendars {
        println!("  {}  {}", c.id, c.name);
    }
    Ok(ExitCode::SUCCESS)
}

fn watch_line(w: &CalendarWatchStatus) -> String {
    format!(
        "EventKit observer: {}; change notifications received: {}{}",
        if w.watching { "on" } else { "off" },
        w.notifications,
        w.last_notification
            .as_deref()
            .map(|t| format!(" (last {t})"))
            .unwrap_or_default()
    )
}

/// `lh calendar watch [--test]` (change fix-known-issues-2026-12): the self-test of EventKit
/// change notifications. Only reads the daemon's counters; never touches EventKit itself.
async fn watch(d: &Daemon, test: bool, timeout: u64) -> Result<ExitCode, Failure> {
    let w: CalendarWatchStatus = d.get("/v1/calendar/watch").await?;
    println!("{}", watch_line(&w));
    if !test {
        return Ok(ExitCode::SUCCESS);
    }
    if !w.watching {
        println!(
            "The observer starts once an EventKit account is connected with full access (lh calendar connect eventkit); calendar changes are then also re-read every calendar.eventkit_refresh_minutes."
        );
        return Ok(ExitCode::from(1));
    }
    println!("Now add, move or delete an event in Calendar.app (waiting up to {timeout} s)…");
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(timeout) {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let now: CalendarWatchStatus = d.get("/v1/calendar/watch").await?;
        if now.notifications > w.notifications {
            println!("calendar change notification received");
            println!("{}", watch_line(&now));
            return Ok(ExitCode::SUCCESS);
        }
    }
    println!(
        "No change notification within {timeout} s. Live updates still work through the periodic re-read (calendar.eventkit_refresh_minutes); look for «calendar change notification received» in `lh service logs`."
    );
    Ok(ExitCode::from(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_line_location_printed_on_one_line() {
        let e = CalendarEvent {
            calendar_id: "c".into(),
            account_id: "a".into(),
            calendar: "Домашний".into(),
            uid: "u".into(),
            instance: "i".into(),
            title: "Встреча".into(),
            location: Some("Кутузовский проезд, 36\nMoscow\nRussia".into()),
            start: "2026-12-02T17:30:00+03:00".into(),
            end: "2026-12-02T18:30:00+03:00".into(),
            all_day: false,
            tz: None,
            status: "confirmed".into(),
            busy: true,
            recurring: false,
            attendees: Vec::new(),
        };
        let (_, l) = line(&e);
        assert!(!l.contains('\n'), "{l}");
        assert!(
            l.contains("— Кутузовский проезд, 36 Moscow Russia  [Домашний]"),
            "{l}"
        );
    }
}
