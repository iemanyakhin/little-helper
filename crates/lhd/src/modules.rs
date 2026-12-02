//! Module registry (spec: module-registry; concept §5.13).
//!
//! A module declares parts, screens and scheduler jobs here; its tools are added to the tool
//! registry with a scope ([`crate::tools::Registry::with_in`]). Whether a module and each part
//! is on comes from the effective settings document (`modules.<id>.enabled`,
//! `modules.<id>.<part>`) and is computed again at every use, so changes apply without a
//! restart. Turning a module off only changes settings: its data (`modules/<id>/` in the data
//! directory, its tables) is never touched here.

use std::collections::{BTreeMap, BTreeSet};

use lh_core::i18n::{Lang, t};
use lh_core::tr;
use lh_proto::{ModuleInfo, ModuleItem, ModulePart};
use serde_json::Value;

use crate::settings::{SettingsFile, get_path, to_doc};

/// Directory of a module's data inside the data directory.
pub const DATA_DIR: &str = "modules";

/// A screen or scheduler job a module contributes, optionally tied to a part. Titles and
/// descriptions are catalog keys (`lh_core::i18n`), shown in the UI language.
#[derive(Debug, Clone)]
pub struct ItemDecl {
    pub id: &'static str,
    pub title: &'static str,
    pub part: Option<&'static str>,
}

#[derive(Debug, Clone)]
pub struct PartDecl {
    pub id: &'static str,
    pub title: &'static str,
}

/// One module's declaration.
#[derive(Debug, Clone)]
pub struct ModuleDecl {
    pub id: &'static str,
    pub title: &'static str,
    /// What turns on with the module (shown before enabling it).
    pub description: &'static str,
    /// What the user can say to turn it on, quoted in the system prompt while it is off.
    pub enable_phrase: &'static str,
    pub parts: Vec<PartDecl>,
    pub screens: Vec<ItemDecl>,
    pub jobs: Vec<ItemDecl>,
}

/// Which modules and parts are on right now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Active {
    /// `None`: everything is active (no registry, e.g. bare tool tests).
    on: Option<BTreeMap<String, BTreeSet<String>>>,
}

impl Active {
    /// Everything allowed.
    pub fn all() -> Active {
        Active { on: None }
    }

    /// Whether something scoped to `module` (and `part`) is active.
    pub fn allows(&self, module: &str, part: Option<&str>) -> bool {
        let Some(on) = &self.on else {
            return true;
        };
        match on.get(module) {
            None => false,
            Some(parts) => part.is_none_or(|p| parts.contains(p)),
        }
    }
}

/// The daemon's modules.
#[derive(Debug, Clone)]
pub struct ModuleRegistry {
    modules: Vec<ModuleDecl>,
}

fn item(id: &'static str, title: &'static str, part: Option<&'static str>) -> ItemDecl {
    ItemDecl { id, title, part }
}

impl ModuleRegistry {
    /// The built-in modules: `productivity` ("Productivity and goals").
    pub fn builtin() -> ModuleRegistry {
        ModuleRegistry {
            modules: vec![productivity()],
        }
    }

    pub fn modules(&self) -> &[ModuleDecl] {
        &self.modules
    }

    pub fn get(&self, id: &str) -> Option<&ModuleDecl> {
        self.modules.iter().find(|m| m.id == id)
    }

    /// Modules and parts that are on in these settings.
    pub fn active(&self, s: &SettingsFile) -> Active {
        let doc = to_doc(s);
        let mut on = BTreeMap::new();
        for m in &self.modules {
            if !flag(&doc, &format!("modules.{}.enabled", m.id), false) {
                continue;
            }
            let parts = m
                .parts
                .iter()
                .filter(|p| flag(&doc, &format!("modules.{}.{}", m.id, p.id), true))
                .map(|p| p.id.to_string())
                .collect();
            on.insert(m.id.to_string(), parts);
        }
        Active { on: Some(on) }
    }

    /// One system-prompt line per module that is off, so the assistant knows the module exists
    /// and suggests enabling it instead of improvising (no tools are added). Empty when every
    /// module is on. The instruction is for the model (English); the module title and the
    /// enabling phrase are in the UI language, as the user sees them.
    pub fn off_hints(&self, active: &Active, lang: Lang) -> String {
        self.modules
            .iter()
            .filter(|m| !active.allows(m.id, None))
            .map(|m| {
                format!(
                    "Module «{}» is off: {} are unavailable. If the user asks for any of it, do not improvise with other tools; say the module is off and suggest enabling it (Settings → Modules, or the phrase «{}», which you can apply with settings_change `modules.{}.enabled` = true after the user confirms).",
                    t(lang, m.title),
                    t(lang, m.description),
                    t(lang, m.enable_phrase),
                    m.id
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// `GET /v1/modules`: every module with the state of its parts, screens, tools and jobs.
    /// `tools` are `(name, module, part)` of the scoped tools in the tool registry.
    pub fn view(
        &self,
        s: &SettingsFile,
        tools: &[(String, String, Option<String>)],
    ) -> Vec<ModuleInfo> {
        let doc = to_doc(s);
        let lang = s.ui.language;
        let active = self.active(s);
        let items = |m: &ModuleDecl, list: &[ItemDecl]| -> Vec<ModuleItem> {
            list.iter()
                .map(|i| ModuleItem {
                    id: i.id.to_string(),
                    title: t(lang, i.title).to_string(),
                    part: i.part.map(str::to_string),
                    active: active.allows(m.id, i.part),
                })
                .collect()
        };
        self.modules
            .iter()
            .map(|m| ModuleInfo {
                id: m.id.to_string(),
                title: t(lang, m.title).to_string(),
                description: t(lang, m.description).to_string(),
                enabled: active.allows(m.id, None),
                parts: m
                    .parts
                    .iter()
                    .map(|p| ModulePart {
                        id: p.id.to_string(),
                        title: t(lang, p.title).to_string(),
                        enabled: flag(&doc, &format!("modules.{}.{}", m.id, p.id), true),
                    })
                    .collect(),
                screens: items(m, &m.screens),
                tools: tools
                    .iter()
                    .filter(|(_, module, _)| module == m.id)
                    .map(|(name, _, part)| ModuleItem {
                        id: name.clone(),
                        title: String::new(),
                        part: part.clone(),
                        active: active.allows(m.id, part.as_deref()),
                    })
                    .collect(),
                jobs: items(m, &m.jobs),
            })
            .collect()
    }

    /// What a settings key toggles, for the approval of `settings_change`: `(module, part)`
    /// when the key is `modules.<id>.enabled` or `modules.<id>.<part>`.
    pub fn toggle_of(&self, key: &str) -> Option<(&ModuleDecl, Option<&PartDecl>)> {
        let rest = key.strip_prefix("modules.")?;
        let (id, flag) = rest.split_once('.')?;
        let m = self.get(id)?;
        if flag == "enabled" {
            return Some((m, None));
        }
        m.parts.iter().find(|p| p.id == flag).map(|p| (m, Some(p)))
    }

    /// A human description of what a module or part brings: screens, jobs and tools.
    pub fn describe(
        &self,
        m: &ModuleDecl,
        part: Option<&PartDecl>,
        tools: &[(String, String, Option<String>)],
        lang: Lang,
    ) -> String {
        let pick = |list: &[ItemDecl]| -> Vec<&'static str> {
            list.iter()
                .filter(|i| part.is_none() || i.part == part.map(|p| p.id))
                .map(|i| t(lang, i.title))
                .collect()
        };
        let screens = pick(&m.screens);
        let jobs = pick(&m.jobs);
        let tools: Vec<&str> = tools
            .iter()
            .filter(|(_, module, p)| {
                module == m.id && (part.is_none() || p.as_deref() == part.map(|x| x.id))
            })
            .map(|(n, _, _)| n.as_str())
            .collect();
        let none = |v: &[&str]| {
            if v.is_empty() {
                t(lang, "module.items_none").to_string()
            } else {
                v.join(", ")
            }
        };
        let module = t(lang, m.title);
        let head = match part {
            None => tr!(
                lang,
                "module.head",
                module = module,
                description = t(lang, m.description)
            ),
            Some(p) => tr!(
                lang,
                "module.part_head",
                module = module,
                part = t(lang, p.title)
            ),
        };
        let items = tr!(
            lang,
            "module.items",
            screens = none(&screens),
            jobs = none(&jobs),
            tools = none(&tools)
        );
        format!("{head}\n{items}")
    }
}

fn flag(doc: &Value, key: &str, default: bool) -> bool {
    get_path(doc, key)
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

/// "Productivity and goals" (concept §5.13): declared now, implemented by `lh-tasks` (B3–B7).
fn productivity() -> ModuleDecl {
    ModuleDecl {
        id: "productivity",
        title: "module.productivity.title",
        description: "module.productivity.description",
        enable_phrase: "module.productivity.enable_phrase",
        parts: vec![
            PartDecl {
                id: "goals",
                title: "module.productivity.part.goals",
            },
            PartDecl {
                id: "weekly_review",
                title: "module.productivity.part.weekly_review",
            },
        ],
        screens: vec![
            item("today", "module.productivity.screen.today", None),
            item("inbox", "module.productivity.screen.inbox", None),
            item("actions", "module.productivity.screen.actions", None),
            item("goals", "module.productivity.screen.goals", Some("goals")),
        ],
        jobs: vec![
            item(
                "morning_brief",
                "module.productivity.job.morning_brief",
                None,
            ),
            item(
                "weekly_review",
                "module.productivity.job.weekly_review",
                Some("weekly_review"),
            ),
            item(
                "goal_nudges",
                "module.productivity.job.goal_nudges",
                Some("goals"),
            ),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(f: impl FnOnce(&mut SettingsFile)) -> SettingsFile {
        let mut s = SettingsFile::default();
        f(&mut s);
        s
    }

    #[test]
    fn active_follows_flags() {
        let r = ModuleRegistry::builtin();
        let off = r.active(&SettingsFile::default());
        assert!(!off.allows("productivity", None));
        assert!(!off.allows("productivity", Some("goals")));
        let on = r.active(&with(|s| s.modules.productivity.enabled = true));
        assert!(on.allows("productivity", None));
        assert!(on.allows("productivity", Some("goals")));
        let no_goals = r.active(&with(|s| {
            s.modules.productivity.enabled = true;
            s.modules.productivity.goals = false;
        }));
        assert!(no_goals.allows("productivity", None));
        assert!(!no_goals.allows("productivity", Some("goals")));
        assert!(no_goals.allows("productivity", Some("weekly_review")));
        assert!(!no_goals.allows("unknown", None));
        assert!(Active::all().allows("anything", Some("x")));
    }

    #[test]
    fn toggle_and_description() {
        let r = ModuleRegistry::builtin();
        let (m, p) = r.toggle_of("modules.productivity.enabled").unwrap();
        assert_eq!((m.id, p.map(|p| p.id)), ("productivity", None));
        let (_, p) = r.toggle_of("modules.productivity.goals").unwrap();
        assert_eq!(p.unwrap().id, "goals");
        assert!(r.toggle_of("nudges.tone").is_none());
        let d = r.describe(m, None, &[], Lang::En);
        assert!(d.contains("Today, Inbox, Actions, Goals"), "{d}");
        assert!(d.contains("Morning brief"), "{d}");
        assert!(d.contains("keeps all its data"), "{d}");
    }

    #[test]
    fn module_texts_in_russian_and_english() {
        let r = ModuleRegistry::builtin();
        let (m, _) = r.toggle_of("modules.productivity.enabled").unwrap();
        let (_, goals) = r.toggle_of("modules.productivity.goals").unwrap();
        let tools = [(
            "goal_checkin".to_string(),
            "productivity".to_string(),
            Some("goals".to_string()),
        )];
        assert_eq!(
            r.describe(m, goals, &tools, Lang::Ru),
            "Продуктивность и цели — часть «Цели»\nЭкраны: Цели. Задачи по расписанию: Напоминания о целях. Инструменты ассистента: goal_checkin. При выключении все данные сохраняются."
        );
        assert_eq!(
            r.describe(m, goals, &tools, Lang::En),
            "Productivity and goals — part «Goals»\nScreens: Goals. Scheduled jobs: Goal reminders. Tools for the assistant: goal_checkin. Turning it off keeps all its data."
        );
        let ru = r.describe(m, None, &[], Lang::Ru);
        assert!(
            ru.starts_with("Продуктивность и цели: сбор во «Входящие»"),
            "{ru}"
        );
        assert!(ru.contains("Инструменты ассистента: пока нет"), "{ru}");
        let mut s = SettingsFile::default();
        let v = r.view(&s, &[]);
        assert_eq!(v[0].title, "Продуктивность и цели");
        assert_eq!(v[0].parts[0].title, "Цели");
        assert_eq!(v[0].screens[1].title, "Входящие");
        s.ui.language = Lang::En;
        let v = r.view(&s, &[]);
        assert_eq!(v[0].title, "Productivity and goals");
        assert_eq!(v[0].jobs[0].title, "Morning brief");
        let hint = r.off_hints(&r.active(&SettingsFile::default()), Lang::Ru);
        assert!(
            hint.contains("«Продуктивность и цели» is off")
                && hint.contains("«включи модуль продуктивности»"),
            "{hint}"
        );
    }
}
