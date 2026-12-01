//! Inbox capture (spec: tasks-capture; add-tasks-capture design): store a thought at once,
//! without a model; attachments copied into the data directory; a suggested date from the
//! temporal rules, resolved against the capture time; change events.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::{Timestamp, ZonedDateTime};
use lh_proto::{InboxAttachment, InboxChanged, InboxItem, InboxPatch, InboxSource, SuggestedDate};
use lh_time::parse::parse_rules;
use lh_time::{Lang, Prefs, Resolution};
use tokio::sync::broadcast;

use crate::modules::{self, ModuleRegistry};
use crate::store::{Store, StoreError};
use crate::temporal::TimeCtx;

/// The module the Inbox belongs to.
pub const MODULE: &str = "productivity";

/// Item statuses of this change (B4/B5 add the full item model).
pub const STATUSES: &[&str] = &["inbox", "processed", "trashed"];

/// Channels a client may send; `thread` is set only by the agent tool.
pub const CLIENT_CHANNELS: &[&str] = &["cli", "app", "hotkey", "telegram", "api"];

/// Channel of items added by the agent tool.
pub const THREAD_CHANNEL: &str = "thread";

pub const MAX_TEXT_CHARS: usize = 20_000;
pub const MAX_REF_CHARS: usize = 200;
pub const MAX_FILES: usize = 10;
/// Total decoded attachment bytes of one capture (25 MiB).
pub const MAX_ATTACHMENT_BYTES: usize = 25 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq)]
pub enum InboxError {
    Invalid(String),
    NotFound(String),
    Internal(String),
}

impl std::fmt::Display for InboxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InboxError::Invalid(m) | InboxError::Internal(m) => write!(f, "{m}"),
            InboxError::NotFound(id) => write!(f, "inbox item {id} not found"),
        }
    }
}

impl From<StoreError> for InboxError {
    fn from(e: StoreError) -> Self {
        InboxError::Internal(e.to_string())
    }
}

pub type Result<T, E = InboxError> = std::result::Result<T, E>;

/// One capture as the daemon receives it (attachments already decoded).
#[derive(Debug, Clone, Default)]
pub struct Capture {
    pub text: String,
    pub channel: String,
    pub reference: Option<String>,
    pub attachments: Vec<(String, Vec<u8>)>,
}

/// The Inbox: storage, suggestions, attachment files and change events.
pub struct Inbox {
    store: Store,
    time: Arc<TimeCtx>,
    modules: Arc<ModuleRegistry>,
    data_dir: PathBuf,
    events: broadcast::Sender<InboxChanged>,
}

/// Relative directory of an item's attachments (`/`-separated).
pub fn attachment_dir(id: &str) -> String {
    format!("{}/{MODULE}/inbox/{id}", modules::DATA_DIR)
}

/// A file name that stays inside its directory: last path component only, no control
/// characters, no leading dot, at most 120 characters.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let mut s: String = last
        .chars()
        .map(|c| if c.is_control() { '_' } else { c })
        .collect();
    s = s.trim().to_string();
    if s.starts_with('.') {
        s = format!("_{}", s.trim_start_matches('.'));
    }
    if s.is_empty() || s == "_" {
        s = "file".into();
    }
    if s.chars().count() > MAX_NAME_CHARS {
        s = s.chars().take(MAX_NAME_CHARS).collect();
    }
    s
}

/// `a.pdf` → `a-2.pdf`.
fn numbered(name: &str, n: usize) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem}-{n}.{ext}"),
        _ => format!("{name}-{n}"),
    }
}

/// Safe, unique names for a list of attachments.
pub fn unique_names(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in names {
        let base = safe_name(n);
        let mut name = base.clone();
        let mut i = 2;
        while out.iter().any(|o| o.eq_ignore_ascii_case(&name)) {
            name = numbered(&base, i);
            i += 1;
        }
        out.push(name);
    }
    out
}

/// A resolved phrase as a suggested date (`None` for a duration).
pub(crate) fn suggestion(text: &str, res: &Resolution, lang: Lang) -> Option<SuggestedDate> {
    let mut s = SuggestedDate {
        text: text.to_string(),
        ..SuggestedDate::default()
    };
    match res {
        Resolution::Point(p) => {
            s.value = Some(p.value());
            s.granularity = Some(p.granularity.as_str().into());
            s.display = Some(p.display(lang));
        }
        Resolution::Range { start, end } => {
            s.value = Some(start.value());
            s.end = Some(end.value());
            s.granularity = Some(start.granularity.as_str().into());
            s.display = Some(format!("{} – {}", start.display(lang), end.display(lang)));
        }
        Resolution::Recurrence { rrule, first, .. } => {
            s.value = Some(first.value());
            s.granularity = Some(first.granularity.as_str().into());
            s.rrule = Some(rrule.clone());
            s.display = Some(first.display(lang));
        }
        Resolution::Ambiguous {
            candidates,
            question,
            ..
        } => {
            s.candidates = candidates.iter().filter_map(Resolution::primary).collect();
            s.question = Some(question.clone());
        }
        // an amount of time ("30 минут") is an estimate, not a date
        Resolution::Duration { .. } => return None,
    }
    Some(s)
}

/// The suggested date of `text` captured at `at`, by the rules only, and the time phrase the
/// rules do not cover. When something is uncovered there is no suggestion: the rules saw only
/// part of the expression (clarification resolves the whole span later).
pub fn suggest_at(
    text: &str,
    at: &ZonedDateTime,
    prefs: &Prefs,
) -> (Option<SuggestedDate>, Option<String>) {
    let parsed = parse_rules(text);
    if let Some(span) = parsed.model_span(text) {
        return (None, Some(span.text));
    }
    let lang = Lang::detect(text);
    let zone = at.time_zone().clone();
    let s = parsed.found.iter().find_map(|f| {
        lh_time::resolve(&f.expr, at.timestamp(), &zone, prefs)
            .ok()
            .and_then(|r| suggestion(&f.text, &r, lang))
    });
    (s, None)
}

fn check_text(text: &str, allow_empty: bool) -> Result<String> {
    let t = text.trim().to_string();
    if t.is_empty() && !allow_empty {
        return Err(InboxError::Invalid(
            "`text` must not be empty (or attach a file)".into(),
        ));
    }
    let n = t.chars().count();
    if n > MAX_TEXT_CHARS {
        return Err(InboxError::Invalid(format!(
            "`text` has {n} characters; the limit is {MAX_TEXT_CHARS}"
        )));
    }
    Ok(t)
}

fn check_status(s: &str) -> Result<()> {
    if STATUSES.contains(&s) {
        Ok(())
    } else {
        Err(InboxError::Invalid(format!(
            "unknown status `{s}`; expected one of: {}",
            STATUSES.join(", ")
        )))
    }
}

fn write_files(dir: &Path, files: &[(String, Vec<u8>)]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (name, bytes) in files {
        let tmp = dir.join(format!(".{name}.tmp"));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, dir.join(name))?;
    }
    Ok(())
}

fn remove_dir(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("cannot remove {}: {e}", dir.display()),
    }
}

impl Inbox {
    pub fn new(
        store: Store,
        time: Arc<TimeCtx>,
        modules: Arc<ModuleRegistry>,
        data_dir: PathBuf,
    ) -> Inbox {
        Inbox {
            store,
            time,
            modules,
            data_dir,
            events: broadcast::channel(64).0,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<InboxChanged> {
        self.events.subscribe()
    }

    /// Now in the user's zone.
    pub fn now(&self) -> ZonedDateTime {
        self.time.now()
    }

    /// Whether the productivity module is on now.
    pub fn module_enabled(&self) -> bool {
        self.modules
            .active(&self.time.settings.current())
            .allows(MODULE, None)
    }

    pub(crate) fn publish(&self, change: &str, id: &str, item: Option<InboxItem>) {
        let _ = self.events.send(InboxChanged {
            change: change.into(),
            id: id.into(),
            item,
        });
    }

    /// Suggested date for `text` captured at `created_at` (stored format).
    async fn suggest(
        &self,
        text: &str,
        created_at: &str,
    ) -> (Option<SuggestedDate>, Option<String>) {
        let at = created_at
            .parse::<Timestamp>()
            .unwrap_or_else(|_| Timestamp::now())
            .to_zoned_datetime(self.time.zone());
        let prefs = self.time.prefs().await;
        suggest_at(text, &at, &prefs)
    }

    /// Store one item: validate, write attachments (all or nothing), suggest a date, insert.
    pub async fn capture(&self, c: Capture) -> Result<InboxItem> {
        let text = check_text(&c.text, !c.attachments.is_empty())?;
        if !CLIENT_CHANNELS.contains(&c.channel.as_str()) && c.channel != THREAD_CHANNEL {
            return Err(InboxError::Invalid(format!(
                "unknown source channel `{}`; expected one of: {}",
                c.channel,
                CLIENT_CHANNELS.join(", ")
            )));
        }
        let reference = c
            .reference
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty());
        if reference
            .as_ref()
            .is_some_and(|r| r.chars().count() > MAX_REF_CHARS)
        {
            return Err(InboxError::Invalid(format!(
                "source `ref` is longer than {MAX_REF_CHARS} characters"
            )));
        }
        if c.attachments.len() > MAX_FILES {
            return Err(InboxError::Invalid(format!(
                "{} attachments; the limit is {MAX_FILES}",
                c.attachments.len()
            )));
        }
        let total: usize = c.attachments.iter().map(|(_, b)| b.len()).sum();
        if total > MAX_ATTACHMENT_BYTES {
            return Err(InboxError::Invalid(format!(
                "attachments have {total} bytes; the limit is {MAX_ATTACHMENT_BYTES} (25 MiB)"
            )));
        }
        let id = uuid::Uuid::now_v7().to_string();
        let created_at = self.store.db().stamp();
        let (suggested_due, uncovered) = self.suggest(&text, &created_at).await;
        let names = unique_names(
            &c.attachments
                .iter()
                .map(|(n, _)| n.clone())
                .collect::<Vec<_>>(),
        );
        let rel = attachment_dir(&id);
        let attachments: Vec<InboxAttachment> = names
            .iter()
            .zip(&c.attachments)
            .map(|(n, (_, b))| InboxAttachment {
                name: n.clone(),
                size: b.len() as u64,
                path: format!("{rel}/{n}"),
            })
            .collect();
        let item = InboxItem {
            id: id.clone(),
            text,
            status: "inbox".into(),
            source: InboxSource {
                channel: c.channel,
                reference,
            },
            updated_at: created_at.clone(),
            created_at,
            attachments,
            suggested_due,
            uncovered,
        };
        let dir = self.data_dir.join(&rel);
        let files: Vec<(String, Vec<u8>)> = names
            .into_iter()
            .zip(c.attachments.into_iter().map(|(_, b)| b))
            .collect();
        let row = item.clone();
        let has_files = !files.is_empty();
        let res = self
            .store
            .call(move |db| {
                if has_files && let Err(e) = write_files(&dir, &files) {
                    remove_dir(&dir);
                    return Err(StoreError::Db(format!(
                        "cannot write attachments to {}: {e}",
                        dir.display()
                    )));
                }
                db.insert_inbox(&row).inspect_err(|_| {
                    if has_files {
                        remove_dir(&dir);
                    }
                })
            })
            .await;
        res?;
        self.publish("created", &item.id, Some(item.clone()));
        Ok(item)
    }

    pub async fn get(&self, id: &str) -> Result<InboxItem> {
        let key = id.to_string();
        self.store
            .call(move |db| db.get_inbox(&key))
            .await?
            .ok_or_else(|| InboxError::NotFound(id.into()))
    }

    /// Items with `status` (`all` or `None` for every status), oldest first.
    pub async fn list(&self, status: Option<&str>) -> Result<Vec<InboxItem>> {
        let status = match status {
            None | Some("all") => None,
            Some(s) => {
                check_status(s)?;
                Some(s.to_string())
            }
        };
        Ok(self
            .store
            .call(move |db| db.list_inbox(status.as_deref()))
            .await?)
    }

    /// Change text and/or status; a new text gets a new suggestion anchored at `created_at`.
    pub async fn update(&self, id: &str, p: InboxPatch) -> Result<InboxItem> {
        if p.text.is_none() && p.status.is_none() {
            return Err(InboxError::Invalid(
                "nothing to change: give `text` and/or `status`".into(),
            ));
        }
        if let Some(s) = &p.status {
            check_status(s)?;
        }
        let mut item = self.get(id).await?;
        if let Some(t) = &p.text {
            let t = check_text(t, !item.attachments.is_empty())?;
            if t != item.text {
                let (s, u) = self.suggest(&t, &item.created_at).await;
                item.text = t;
                item.suggested_due = s;
                item.uncovered = u;
            }
        }
        if let Some(s) = p.status {
            item.status = s;
        }
        item.updated_at = self.store.db().stamp();
        let row = item.clone();
        if !self.store.call(move |db| db.update_inbox(&row)).await? {
            return Err(InboxError::NotFound(id.into()));
        }
        self.publish("updated", id, Some(item.clone()));
        Ok(item)
    }

    /// Remove an item and its attachment files.
    pub async fn delete(&self, id: &str) -> Result<()> {
        let key = id.to_string();
        let dir = self.data_dir.join(attachment_dir(id));
        let existed = self
            .store
            .call(move |db| {
                let existed = db.delete_inbox(&key)?;
                if existed {
                    remove_dir(&dir);
                }
                Ok(existed)
            })
            .await?;
        if !existed {
            return Err(InboxError::NotFound(id.into()));
        }
        self.publish("deleted", id, None);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-01T09:48 Europe/Moscow, a Tuesday.
    fn now() -> ZonedDateTime {
        "2026-12-01T09:48:00[Europe/Moscow]"
            .parse::<ZonedDateTime>()
            .unwrap()
    }

    fn suggest(text: &str) -> (Option<SuggestedDate>, Option<String>) {
        suggest_at(text, &now(), &Prefs::default())
    }

    /// tasks-capture "Weekday deadline".
    #[test]
    fn weekday_deadline() {
        let (s, u) = suggest("купить подарок маме до пятницы");
        let s = s.expect("suggestion");
        assert_eq!(s.value.as_deref(), Some("2026-12-04"), "{s:?}");
        assert_eq!(s.text, "до пятницы");
        assert_eq!(s.granularity.as_deref(), Some("date"));
        assert!(s.display.unwrap().contains("4 дек"));
        assert_eq!(u, None);
    }

    /// tasks-capture "Time of day".
    #[test]
    fn time_of_day() {
        let (s, _) = suggest("позвонить Олегу завтра в 10");
        let s = s.expect("suggestion");
        assert_eq!(
            s.value.as_deref(),
            Some("2026-12-02T10:00:00+03:00"),
            "{s:?}"
        );
        assert_eq!(s.granularity.as_deref(), Some("datetime"));
    }

    /// tasks-capture "No time phrase".
    #[test]
    fn no_time_phrase() {
        assert_eq!(suggest("идея: подкаст про GTD"), (None, None));
    }

    /// tasks-capture "Uncovered phrase".
    #[test]
    fn uncovered_phrase() {
        let (s, u) = suggest("созвониться часа через два");
        assert_eq!(s, None);
        assert_eq!(u.as_deref(), Some("часа через два"));
    }

    /// tasks-capture "Edit keeps the capture anchor" (pure part: the anchor decides).
    #[test]
    fn edit_keeps_the_capture_anchor() {
        let (s, _) = suggest("сделать завтра");
        assert_eq!(s.unwrap().value.as_deref(), Some("2026-12-02"));
        let later = now().with().day(3).build().unwrap();
        let (s, _) = suggest_at("сделать завтра", &later, &Prefs::default());
        assert_eq!(s.unwrap().value.as_deref(), Some("2026-12-04"));
    }

    #[test]
    fn duration_is_not_a_date() {
        let (s, _) = suggest("разобрать почту, 30 минут");
        assert_eq!(s, None);
    }

    #[test]
    fn ambiguous_keeps_candidates() {
        // "в следующий четверг" on a Monday: this week's or next week's (no stored rule)
        let mon = "2026-11-30T09:00:00[Europe/Moscow]"
            .parse::<ZonedDateTime>()
            .unwrap();
        let (s, _) = suggest_at("позвонить в следующий четверг", &mon, &Prefs::default());
        let s = s.expect("suggestion");
        assert_eq!(s.value, None);
        assert_eq!(s.candidates, ["2026-12-03", "2026-12-10"]);
        assert!(s.question.is_some());
    }

    #[test]
    fn safe_names() {
        assert_eq!(safe_name("../чек.pdf"), "чек.pdf");
        assert_eq!(safe_name("C:\\tmp\\a.txt"), "a.txt");
        assert_eq!(safe_name(".env"), "_env");
        assert_eq!(safe_name("..."), "file");
        assert_eq!(safe_name(""), "file");
        assert_eq!(safe_name("a\nb"), "a_b");
        assert_eq!(safe_name(&"x".repeat(300)).chars().count(), MAX_NAME_CHARS);
        assert_eq!(
            unique_names(&[
                "a.pdf".into(),
                "dir/a.pdf".into(),
                "A.PDF".into(),
                "b".into()
            ]),
            ["a.pdf", "a-2.pdf", "A-3.PDF", "b"]
        );
    }
}
