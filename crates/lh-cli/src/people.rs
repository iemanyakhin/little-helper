//! `lh people list|show|add|alias|merge|split|note|log|capture|proposals|accept|reject|rm|
//! restore|deleted` (spec: cli-people; changes add-people-v0, people-delete). Dates and «N дней назад» come from the daemon,
//! computed by code.

use std::process::ExitCode;
use std::time::Duration;

use clap::Subcommand;
use lh_client::{Daemon, encode};
use lh_proto::MemoryFact;
use lh_proto::people::{
    AcceptProposal, AliasChange, CaptureRequest, DeletedPeople, InteractionView, MergeRequest,
    NewInteraction, NewPerson, PeopleList, PeopleProposal, PersonChoice, PersonDeleted,
    PersonDetail, PersonNote, PersonRef, PersonSummary, ProposalAccepted, ProposalList, Resolved,
};

use crate::chat::report;

/// A capture waits for the model.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Subcommand, Debug)]
pub enum PeopleCommand {
    /// People you know (persons by default), not contacted longest first.
    List {
        /// Part of a name.
        query: Option<String>,
        /// person, org, topic or all.
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// One person: other names, last contact, facts, interactions, waiting items, meetings.
    Show {
        /// Id, name or alias.
        name: String,
        #[arg(long)]
        json: bool,
    },
    /// Add a person (private by default), an organization or a topic.
    Add {
        name: String,
        /// Another name (repeatable): diminutives, spellings.
        #[arg(long = "alias")]
        aliases: Vec<String>,
        /// An email address (matches calendar attendees; repeatable).
        #[arg(long = "email")]
        emails: Vec<String>,
        /// person (default), org or topic.
        #[arg(long)]
        kind: Option<String>,
        /// Not private: may go to cloud models and the backup.
        #[arg(long)]
        public: bool,
        #[arg(long)]
        json: bool,
    },
    /// Add or remove other names (and emails) of a person.
    Alias {
        person: String,
        /// Names to add.
        names: Vec<String>,
        /// Names to remove (repeatable).
        #[arg(long = "remove")]
        remove: Vec<String>,
        #[arg(long = "email")]
        emails: Vec<String>,
        #[arg(long = "remove-email")]
        remove_emails: Vec<String>,
    },
    /// Merge `from` into `into` (reversible with split; nothing is rewritten).
    Merge { into: String, from: String },
    /// Undo a merge: the merged entity (by id or one of its own names) stands alone again.
    Split { merged: String },
    /// A note about a person, stored as a private fact.
    Note {
        person: String,
        text: String,
        /// Not private.
        #[arg(long)]
        public: bool,
    },
    /// Record a meeting, conversation or message with people.
    Log {
        /// Ids or names.
        #[arg(required = true)]
        people: Vec<String>,
        /// meeting, conversation (default) or message.
        #[arg(long)]
        kind: Option<String>,
        /// A date or a phrase («вчера», «в прошлый вторник»); default today.
        #[arg(long)]
        when: Option<String>,
        #[arg(long, default_value = "")]
        note: String,
    },
    /// «встретил Ивана, он ищет дизайнера»: the model proposes, you accept or reject.
    Capture {
        text: String,
        #[arg(long)]
        json: bool,
    },
    /// Capture proposals waiting for review.
    Proposals {
        #[arg(long)]
        json: bool,
    },
    /// Accept a proposal; `--choose 1=<id>` or `--choose 1=new` picks a person by position.
    Accept {
        id: String,
        #[arg(long = "choose", value_name = "N=ID|new")]
        choose: Vec<String>,
    },
    /// Reject a proposal.
    Reject { id: String },
    /// Delete a person (with everyone merged into them): their facts are erased, meetings
    /// with only them removed, shared ones kept without them. Restorable for 7 days with
    /// `lh people restore <id>`.
    Rm {
        person: String,
        /// Erase at once: nothing to restore.
        #[arg(long)]
        now: bool,
        /// Do not ask (with --now).
        #[arg(long, short)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Bring a deleted person back (within 7 days).
    Restore { id: String },
    /// Deleted people that can still be restored.
    Deleted {
        #[arg(long)]
        json: bool,
    },
}

fn json_out<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

/// `1 день`, `2 дня`, `5 дней`.
pub fn days_ru(n: i64) -> String {
    let m10 = n % 10;
    let m100 = n % 100;
    let w = if m10 == 1 && m100 != 11 {
        "день"
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        "дня"
    } else {
        "дней"
    };
    format!("{n} {w}")
}

/// «последний контакт 13 дней назад (2026-11-20)» or «контактов не было».
pub fn last_contact(p: &PersonSummary) -> String {
    match (&p.last_contact, p.days_since_contact) {
        (Some(d), Some(0)) => format!("последний контакт сегодня ({d})"),
        (Some(d), Some(n)) => format!("последний контакт {} назад ({d})", days_ru(n)),
        _ => "контактов не было".into(),
    }
}

fn kind_ru(k: &str) -> &'static str {
    match k {
        "meeting" => "встреча",
        "message" => "сообщение",
        _ => "разговор",
    }
}

fn row(p: &PersonSummary) -> String {
    let mut s = p.name.clone();
    if p.private {
        s.push_str(" 🔒");
    }
    if !p.aliases.is_empty() {
        s.push_str(&format!(" ({})", p.aliases.join(", ")));
    }
    if p.kind != "person" {
        s.push_str(&format!(" [{}]", p.kind));
    }
    s.push_str(&format!(" — {}", last_contact(p)));
    if p.open_waiting > 0 {
        s.push_str(&format!(", ждём: {}", p.open_waiting));
    }
    if let Some(m) = &p.next_meeting {
        s.push_str(&format!(", встреча {m}"));
    }
    s
}

fn interaction_line(i: &InteractionView) -> String {
    let who: Vec<&str> = i.people.iter().map(|p| p.name.as_str()).collect();
    let mut s = format!("{} {} — {}", i.date, kind_ru(&i.kind), who.join(", "));
    if !i.note.is_empty() {
        s.push_str(&format!(": {}", i.note));
    }
    s
}

pub fn print_detail(d: &PersonDetail) {
    let p = &d.person;
    println!(
        "{}{}",
        p.name,
        if p.private {
            " 🔒 (личное)"
        } else {
            ""
        }
    );
    println!("id: {}", p.id);
    if !p.aliases.is_empty() {
        println!("другие имена: {}", p.aliases.join(", "));
    }
    if !d.emails.is_empty() {
        println!("email: {}", d.emails.join(", "));
    }
    println!("{}, контактов: {}", last_contact(p), p.contact_count);
    for m in &d.merged {
        println!("объединён: {} ({})", m.name, m.id);
    }
    if !d.facts.is_empty() {
        println!("\nФакты:");
        for f in &d.facts {
            let src = match &f.source {
                lh_proto::FactSource::Thread { thread_id, seq } => {
                    format!("разговор {thread_id} #{seq}")
                }
                lh_proto::FactSource::Mcp { client } => format!("MCP {client}"),
                lh_proto::FactSource::Manual => "вручную".into(),
            };
            println!(
                "- {} [{src}{}]",
                f.text,
                if f.private { ", личное" } else { "" }
            );
        }
    }
    if !d.interactions.is_empty() {
        println!("\nВзаимодействия:");
        for i in &d.interactions {
            println!("- {}", interaction_line(i));
        }
    }
    if !d.waiting.is_empty() {
        println!("\nЖдём от него:");
        for w in &d.waiting {
            println!("- {}", w.title);
        }
    }
    if !d.upcoming.is_empty() {
        println!("\nВстречи в календаре:");
        for m in &d.upcoming {
            println!("- {} {}", m.start, m.title);
        }
    }
    if p.kind == "person" {
        println!("\n{}", meetings_hint(d));
    }
}

/// How calendar meetings are matched to the person (fix-acceptance-2026-12-03).
pub fn meetings_hint(d: &PersonDetail) -> String {
    let p = &d.person;
    let mut names = vec![format!("«{}»", p.name)];
    names.extend(p.aliases.iter().map(|a| format!("«{a}»")));
    if d.emails.is_empty() {
        format!(
            "Встречи из календаря: нет email — засчитываются только встречи, где участник записан именем {}; у многих событий участники видны только по email. Добавьте: lh people alias \"{}\" --email адрес@пример.ru",
            names.join(" или "),
            p.name
        )
    } else {
        format!(
            "Встречи из календаря: засчитываются события, где среди участников есть {} или участник с именем {}.",
            d.emails.join(", "),
            names.join(" или ")
        )
    }
}

/// «Иван» — several persons: who they are and how to pick one.
pub fn ambiguous_text(name: &str, candidates: &[PersonRef]) -> String {
    let mut s = format!("«{}» — это несколько человек:\n", name.trim());
    for c in candidates {
        s.push_str(&format!("- {} ({})\n", c.name, c.id));
    }
    s.push_str("Уточните: lh people show <id> или полное имя.\n");
    s
}

fn print_proposal(p: &PeopleProposal) {
    println!("Предложение {} ({}, {})", p.id, kind_ru(&p.kind), p.date);
    for (i, x) in p.people.iter().enumerate() {
        let what = match (&x.id, x.candidates.is_empty()) {
            (Some(id), _) => format!("известен ({id})"),
            (None, true) => "новый человек".into(),
            (None, false) => format!(
                "неоднозначно: {}",
                x.candidates
                    .iter()
                    .map(|c| format!("{} = {}", c.name, c.id))
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        };
        println!("  {}. {} — {what}", i + 1, x.name);
    }
    if !p.note.is_empty() {
        println!("  заметка: {}", p.note);
    }
    for f in &p.facts {
        let who = p
            .people
            .get(f.person)
            .map(|x| x.name.as_str())
            .unwrap_or("?");
        println!("  факт о {who}: {}", f.text);
    }
    for w in &p.warnings {
        println!("  ! {w}");
    }
}

/// `--now` cannot be undone: ask in a terminal, refuse elsewhere without `--yes`.
fn confirm_now(person: &str) -> bool {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        eprintln!("--now стирает без возможности восстановить; добавьте --yes");
        return false;
    }
    print!("Стереть «{person}» без возможности восстановить? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    matches!(line.trim(), "y" | "Y" | "yes" | "д" | "да")
}

pub async fn run(base: &str, cmd: PeopleCommand) -> ExitCode {
    if let PeopleCommand::Rm {
        person,
        now: true,
        yes: false,
        ..
    } = &cmd
        && !confirm_now(person)
    {
        return ExitCode::from(1);
    }
    let d = Daemon::from_env(base);
    let r: Result<(), lh_client::Error> = async {
        match cmd {
            PeopleCommand::List { query, kind, json } => {
                let mut q = Vec::new();
                if let Some(k) = kind {
                    q.push(format!("kind={}", encode(&k)));
                }
                if let Some(t) = query {
                    q.push(format!("q={}", encode(&t)));
                }
                let path = if q.is_empty() {
                    "/v1/people".to_string()
                } else {
                    format!("/v1/people?{}", q.join("&"))
                };
                let l: PeopleList = d.get(&path).await?;
                if json {
                    json_out(&l);
                } else if l.people.is_empty() {
                    println!("Пока никого. Добавить: lh people add «Имя» или lh people capture «встретил …»");
                } else {
                    let mut v = l.people.clone();
                    // not contacted longest first, never contacted last
                    v.sort_by_key(|p| (p.days_since_contact.is_none(), -p.days_since_contact.unwrap_or(0)));
                    for p in &v {
                        println!("{}", row(p));
                    }
                }
            }
            PeopleCommand::Show { name, json } => {
                let p: PersonDetail = match d.get(&format!("/v1/people/{}", encode(&name))).await {
                    Err(lh_client::Error::Api(e)) if e.error.code == "ambiguous" => {
                        // list who it could be (fix-acceptance-2026-12-03)
                        let r: Resolved = d
                            .get(&format!("/v1/people/resolve?name={}", encode(&name)))
                            .await?;
                        if json {
                            json_out(&r);
                        } else {
                            print!("{}", ambiguous_text(&name, &r.candidates));
                        }
                        return Err(lh_client::Error::Other(format!(
                            "«{}» is ambiguous; pick one by id",
                            name.trim()
                        )));
                    }
                    r => r?,
                };
                if json {
                    json_out(&p);
                } else {
                    print_detail(&p);
                }
            }
            PeopleCommand::Add {
                name,
                aliases,
                emails,
                kind,
                public,
                json,
            } => {
                let req = NewPerson {
                    name,
                    kind,
                    aliases,
                    emails,
                    private: public.then_some(false),
                };
                let p: PersonDetail = d.post("/v1/people", &req).await?;
                if json {
                    json_out(&p);
                } else {
                    println!("Добавлен: {} ({})", p.person.name, p.person.id);
                }
            }
            PeopleCommand::Alias {
                person,
                names,
                remove,
                emails,
                remove_emails,
            } => {
                let req = AliasChange {
                    add: names,
                    remove,
                    add_emails: emails,
                    remove_emails,
                };
                let p: PersonDetail = d
                    .post(&format!("/v1/people/{}/aliases", encode(&person)), &req)
                    .await?;
                println!(
                    "{}: {}",
                    p.person.name,
                    if p.person.aliases.is_empty() {
                        "других имён нет".into()
                    } else {
                        p.person.aliases.join(", ")
                    }
                );
            }
            PeopleCommand::Merge { into, from } => {
                let p: PersonDetail = d
                    .post(
                        &format!("/v1/people/{}/merge", encode(&into)),
                        &MergeRequest { from },
                    )
                    .await?;
                println!(
                    "Объединено: {} ({})",
                    p.person.name,
                    p.person.aliases.join(", ")
                );
            }
            PeopleCommand::Rm {
                person, now, json, ..
            } => {
                let path = format!(
                    "/v1/people/{}{}",
                    encode(&person),
                    if now { "?now=true" } else { "" }
                );
                let r: PersonDeleted = d.delete(&path).await?;
                if json {
                    json_out(&r);
                } else {
                    println!(
                        "Удалён: {} — стёрто фактов: {}, встреч удалено: {}, общих встреч без него: {}",
                        r.name, r.facts, r.interactions_removed, r.interactions_detached
                    );
                    match &r.restore_until {
                        Some(until) => println!(
                            "Можно вернуть до {}: lh people restore {}",
                            until.get(..10).unwrap_or(until),
                            r.id
                        ),
                        None => println!("Восстановить нельзя."),
                    }
                }
            }
            PeopleCommand::Restore { id } => {
                let p: PersonDetail = d
                    .post(
                        &format!("/v1/people/{}/restore", encode(&id)),
                        &serde_json::json!({}),
                    )
                    .await?;
                println!("Восстановлен: {} ({})", p.person.name, p.person.id);
            }
            PeopleCommand::Deleted { json } => {
                let l: DeletedPeople = d.get("/v1/people/deleted").await?;
                if json {
                    json_out(&l);
                } else if l.people.is_empty() {
                    println!("Удалённых нет.");
                } else {
                    for p in &l.people {
                        println!(
                            "{}  {}  можно вернуть до {}",
                            p.id,
                            p.name,
                            p.restore_until.get(..10).unwrap_or(&p.restore_until)
                        );
                    }
                }
            }
            PeopleCommand::Split { merged } => {
                let p: PersonDetail = d
                    .post(
                        &format!("/v1/people/{}/split", encode(&merged)),
                        &serde_json::json!({}),
                    )
                    .await?;
                println!("Разделено: {} снова отдельно ({})", p.person.name, p.person.id);
            }
            PeopleCommand::Note {
                person,
                text,
                public,
            } => {
                let f: MemoryFact = d
                    .post(
                        &format!("/v1/people/{}/notes", encode(&person)),
                        &PersonNote {
                            text,
                            private: public.then_some(false),
                        },
                    )
                    .await?;
                println!("Заметка сохранена ({})", f.id);
            }
            PeopleCommand::Log {
                people,
                kind,
                when,
                note,
            } => {
                let req = NewInteraction {
                    kind,
                    people,
                    date: None,
                    when,
                    note,
                    source: None,
                };
                let i: InteractionView = d.post("/v1/people/interactions", &req).await?;
                println!("Записано: {}", interaction_line(&i));
            }
            PeopleCommand::Capture { text, json } => {
                let p: PeopleProposal = d
                    .post_with_timeout(
                        "/v1/people/capture",
                        &CaptureRequest { text, source: None },
                        CAPTURE_TIMEOUT,
                    )
                    .await?;
                if json {
                    json_out(&p);
                } else {
                    print_proposal(&p);
                    println!("Принять: lh people accept {} (неоднозначных: --choose N=<id>|new)", p.id);
                }
            }
            PeopleCommand::Proposals { json } => {
                let l: ProposalList = d.get("/v1/people/proposals").await?;
                if json {
                    json_out(&l);
                } else if l.proposals.is_empty() {
                    println!("Предложений нет.");
                } else {
                    for p in &l.proposals {
                        print_proposal(p);
                    }
                }
            }
            PeopleCommand::Accept { id, choose } => {
                let mut edit = AcceptProposal::default();
                if !choose.is_empty() {
                    let l: ProposalList = d.get("/v1/people/proposals").await?;
                    let p = l
                        .proposals
                        .into_iter()
                        .find(|p| p.id == id)
                        .ok_or_else(|| lh_client::Error::Other(format!("proposal {id} not found")))?;
                    let mut people: Vec<PersonChoice> = p
                        .people
                        .iter()
                        .map(|x| PersonChoice {
                            id: x.id.clone(),
                            name: x.name.clone(),
                        })
                        .collect();
                    for c in &choose {
                        let (n, v) = c.split_once('=').ok_or_else(|| {
                            lh_client::Error::Other(format!("`{c}`: expected N=<id> or N=new"))
                        })?;
                        let i: usize = n.trim().parse().ok().filter(|i| *i >= 1 && *i <= people.len()).ok_or_else(|| {
                            lh_client::Error::Other(format!("`{c}`: no person number {n}"))
                        })?;
                        people[i - 1].id = (v.trim() != "new").then(|| v.trim().to_string());
                    }
                    edit.people = Some(people);
                }
                let a: ProposalAccepted = d
                    .post(&format!("/v1/people/proposals/{}/accept", encode(&id)), &edit)
                    .await?;
                println!("Записано: {}", interaction_line(&a.interaction));
                for c in &a.created {
                    println!("Новый человек: {} ({})", c.name, c.id);
                }
                for f in &a.facts {
                    println!("Факт: {}", f.text);
                }
            }
            PeopleCommand::Reject { id } => {
                let _: lh_proto::Deleted = d
                    .post(
                        &format!("/v1/people/proposals/{}/reject", encode(&id)),
                        &serde_json::json!({}),
                    )
                    .await?;
                println!("Отклонено.");
            }
        }
        Ok(())
    }
    .await;
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => report(e, base),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detail(emails: &[&str]) -> PersonDetail {
        serde_json::from_value(serde_json::json!({
            "person": {"id": "p1", "kind": "person", "name": "Иван Петров", "aliases": ["Ваня"],
                "private": true, "contact_count": 0, "open_waiting": 0},
            "emails": emails,
            "today": "2026-12-03"
        }))
        .unwrap()
    }

    /// Scenario: Person page explains how meetings are matched (fix-acceptance-2026-12-03).
    #[test]
    fn person_page_explains_how_meetings_are_matched() {
        let h = meetings_hint(&detail(&[]));
        assert!(h.contains("нет email"), "{h}");
        assert!(h.contains("lh people alias \"Иван Петров\" --email"), "{h}");
        assert!(h.contains("«Ваня»"), "{h}");
        let h = meetings_hint(&detail(&["ivan@example.com"]));
        assert!(
            h.contains("ivan@example.com") && !h.contains("нет email"),
            "{h}"
        );
    }

    /// Scenario: Ambiguous name lists the candidates.
    #[test]
    fn ambiguous_name_lists_the_candidates() {
        let c: Vec<PersonRef> = serde_json::from_value(serde_json::json!([
            {"id": "a", "kind": "person", "name": "Иван Петров"},
            {"id": "b", "kind": "person", "name": "Иван Сидоров"}
        ]))
        .unwrap();
        let t = ambiguous_text(" Иван ", &c);
        assert!(t.contains("«Иван» — это несколько человек"), "{t}");
        assert!(
            t.contains("- Иван Петров (a)") && t.contains("- Иван Сидоров (b)"),
            "{t}"
        );
    }

    #[test]
    fn russian_day_forms() {
        assert_eq!(days_ru(1), "1 день");
        assert_eq!(days_ru(3), "3 дня");
        assert_eq!(days_ru(11), "11 дней");
        assert_eq!(days_ru(21), "21 день");
        assert_eq!(days_ru(47), "47 дней");
    }
}
