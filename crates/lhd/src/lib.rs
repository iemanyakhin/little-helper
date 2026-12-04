//! Little Helper daemon library: HTTP API router and server startup
//! (specs: daemon-health, daemon-auth, threads, daemon-models).

pub mod api;
pub mod auth;
pub mod auth_api;
pub mod backup;
pub mod backup_api;
pub mod brief;
pub mod brief_api;
pub mod calendar;
pub mod calendar_api;
pub mod calendar_live;
pub mod clarify;
pub mod clarify_api;
pub mod codex;
pub mod codex_api;
pub mod composer;
pub mod diagrams;
pub mod files;
pub mod files_api;
pub mod flows;
pub mod goals;
pub mod goals_api;
pub mod hints;
pub mod inbox;
pub mod inbox_api;
pub mod insights;
pub mod insights_api;
pub mod lists;
pub mod logfile;
pub mod mcp_client;
pub mod mcp_client_api;
pub mod memory;
pub mod memory_api;
pub mod models;
pub mod modules;
pub mod people;
pub mod people_api;
pub mod plan;
pub mod plan_api;
pub mod plans;
pub mod reminders;
pub mod reminders_api;
pub mod review;
pub mod review_api;
pub mod routing;
pub mod routing_api;
pub mod scheduler;
pub mod search_all;
pub mod secrets_api;
pub mod settings;
pub mod settings_api;
pub mod skills;
pub mod skills_api;
pub mod speech;
pub mod speech_api;
pub mod store;
pub mod tasks;
pub mod tasks_api;
pub mod telegram;
pub mod telegram_api;
pub mod temporal;
#[cfg(feature = "testing")]
pub mod testing;
pub mod threads;
pub mod tools;
pub mod undo;
pub mod undo_api;
pub mod voice;
pub mod voice_api;
pub mod workspaces;
pub mod workspaces_api;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use lh_proto::{API_VERSION, ApiError, Health};
use tokio::net::TcpListener;

pub use threads::{Live, ModelClient, Threads};

/// What the daemon is built from; tests inject temp dirs and a fake model client.
pub struct Options {
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
    /// Rebuildable caches (the memory search index). Default: `cache` next to `data_dir`.
    pub cache_dir: PathBuf,
    pub models: Arc<dyn ModelClient>,
    /// Tools offered to the model (the built-in ones unless a test injects others).
    pub tools: Arc<tools::Registry>,
    pub clock: store::Clock,
    /// Calendar sources and the secret store for CalDAV passwords (offline by default).
    pub calendar: calendar::Backends,
    /// The Telegram Bot API and the secret store holding the bot token (offline by default).
    pub telegram: telegram::Config,
    /// Replaces the Telegram sender of briefs (tests).
    pub brief_telegram: Option<Arc<dyn brief::BriefChannel>>,
    /// File roots for `@file` context (the file tools' environment; none in most tests).
    pub fs_env: Option<Arc<tools::ToolEnv>>,
    /// ChatGPT tokens for Codex code tasks (`lhd` passes its sign-in; tests a fake).
    pub codex_auth: Option<Arc<dyn codex::CodexAuth>>,
    /// Codex's own folder with its login (`auth.json`); default `~/.codex` (tests: a temp dir).
    pub codex_user_dir: Option<PathBuf>,
    /// ChatGPT sign-in for `/v1/auth/chatgpt` and how the daemon opens its URL (`lhd`: the
    /// system browser; tests: a recorder).
    pub chatgpt: Option<Arc<lh_models::auth::chatgpt::ChatgptAuth>>,
    pub open_url: Option<auth_api::Opener>,
    /// Run scheduled jobs in the background (`lhd` sets it; tests tick by hand).
    pub run_scheduler: bool,
    /// Long-poll the Telegram Bot API in the background (`lhd` sets it).
    pub run_telegram: bool,
    /// What reads text aloud (change add-tts); `None`: the system voices.
    pub speech: Option<Arc<dyn speech::Engine>>,
    /// Speech recognizer (default: whisper.cpp when built with feature `whisper`; tests: a fake).
    pub stt_engine: Option<Arc<dyn lh_voice::Transcriber>>,
    /// Where speech models are downloaded from (default: Hugging Face; tests: a local server).
    pub stt_models_url: Option<String>,
    /// Offered speech models (default: `lh_voice::models::MODELS`; tests: small fake files).
    pub stt_catalog: Option<Vec<lh_voice::models::ModelSpec>>,
    /// Downloadable neural voices (default: [`speech::piper::Catalog::builtin`]; tests: fake
    /// archives on a local server).
    pub piper_catalog: Option<speech::piper::Catalog>,
}

impl Options {
    pub fn new(data_dir: PathBuf, config_dir: PathBuf, models: Arc<dyn ModelClient>) -> Options {
        let cache_dir = data_dir.with_file_name("cache");
        Options {
            data_dir,
            config_dir,
            cache_dir,
            models,
            tools: Arc::new(tools::Registry::builtin()),
            clock: store::system_clock(),
            calendar: calendar::Backends::offline(),
            telegram: telegram::Config::offline(),
            brief_telegram: None,
            fs_env: None,
            codex_auth: None,
            codex_user_dir: None,
            chatgpt: None,
            open_url: None,
            run_scheduler: false,
            run_telegram: false,
            speech: None,
            stt_engine: None,
            stt_models_url: None,
            stt_catalog: None,
            piper_catalog: None,
        }
    }

    /// Read aloud with `engine` instead of the system voices (tests: [`speech::FakeEngine`]).
    pub fn with_speech(mut self, engine: Arc<dyn speech::Engine>) -> Options {
        self.speech = Some(engine);
        self
    }

    /// Use this speech recognizer and model download URL (tests).
    pub fn with_stt(
        mut self,
        engine: Arc<dyn lh_voice::Transcriber>,
        models_url: Option<String>,
    ) -> Options {
        self.stt_engine = Some(engine);
        self.stt_models_url = models_url;
        self
    }

    /// Long-poll the Telegram Bot API (while `telegram.enabled` is on and a token exists).
    pub fn with_telegram(mut self) -> Options {
        self.run_telegram = true;
        self
    }

    /// Use this Bot API and secret store for Telegram.
    pub fn with_telegram_config(mut self, cfg: telegram::Config) -> Options {
        self.telegram = cfg;
        self
    }

    /// Run scheduled jobs (the morning brief) in the background.
    pub fn with_scheduler(mut self) -> Options {
        self.run_scheduler = true;
        self
    }

    /// Use this cache directory.
    pub fn with_cache(mut self, dir: PathBuf) -> Options {
        self.cache_dir = dir;
        self
    }

    /// Offer files under these roots as `@` context.
    pub fn with_fs_env(mut self, env: Arc<tools::ToolEnv>) -> Options {
        self.fs_env = Some(env);
        self
    }

    /// Use these calendar sources (the real EventKit store and secret store in `main`).
    pub fn with_calendar(mut self, backends: calendar::Backends) -> Options {
        self.calendar = backends;
        self
    }

    /// Use these ChatGPT tokens for Codex code tasks.
    pub fn with_codex_auth(mut self, auth: Arc<dyn codex::CodexAuth>) -> Options {
        self.codex_auth = Some(auth);
        self
    }

    /// Look for Codex's own login in this folder instead of `~/.codex`.
    pub fn with_codex_user_dir(mut self, dir: PathBuf) -> Options {
        self.codex_user_dir = Some(dir);
        self
    }

    /// Serve ChatGPT sign-in (`/v1/auth/chatgpt`) with this source; `open` opens the URL.
    pub fn with_chatgpt(
        mut self,
        auth: Arc<lh_models::auth::chatgpt::ChatgptAuth>,
        open: auth_api::Opener,
    ) -> Options {
        self.chatgpt = Some(auth);
        self.open_url = Some(open);
        self
    }

    /// Replace the tool registry.
    pub fn with_tools(mut self, tools: tools::Registry) -> Options {
        self.tools = Arc::new(tools);
        self
    }
}

/// An opened daemon: database recovered, API token ready.
pub struct Daemon {
    threads: Arc<Threads>,
    backup: Arc<backup::Backup>,
    inbox: Arc<inbox::Inbox>,
    clarify: Arc<clarify::Clarify>,
    tasks: Arc<tasks::Tasks>,
    goals: Arc<goals::Goals>,
    token: Arc<str>,
    started: Instant,
    calendar: Arc<calendar::Calendar>,
    people: Arc<people::People>,
    briefs: Arc<brief::Briefs>,
    scheduler: Arc<scheduler::Scheduler>,
    telegram: Arc<telegram::Telegram>,
    reviews: Arc<review::Reviews>,
    reminders: Arc<reminders::Reminders>,
    workspaces: Arc<workspaces::Workspaces>,
    files: Arc<files::Files>,
    skills: Arc<skills::Skills>,
    mcp: Arc<mcp_client::McpClients>,
    router: Arc<routing::Router>,
    codex: Arc<codex::Codex>,
    voice: Arc<voice::Voice>,
    auth: auth_api::AuthState,
    speaker: Arc<speech::Speaker>,
    plans: Arc<plans::Plans>,
}

impl Daemon {
    /// Open the data directory: create it, load or create the API token, open `lh.db`, close
    /// turns interrupted by a previous stop, read `settings.yaml`.
    pub fn open(o: Options) -> anyhow::Result<Daemon> {
        lh_platform::paths::ensure_dir(&o.data_dir)?;
        let token = auth::load_or_create(&o.data_dir)?;
        let db_path = o.data_dir.join(store::DB_FILE);
        let store = store::Store::open(&db_path, o.clock.clone())
            .map_err(|e| anyhow::anyhow!("cannot open {}: {e}", db_path.display()))?;
        let n = store
            .db()
            .recover()
            .map_err(|e| anyhow::anyhow!("cannot recover interrupted turns: {e}"))?;
        if n > 0 {
            tracing::warn!(
                turns = n,
                "closed turns interrupted by the previous daemon stop"
            );
        }
        let settings = settings::Settings::load(&o.config_dir);
        // every model call of the daemon is routed (change add-model-routing)
        let router = Arc::new(routing::Router::new(
            o.config_dir.clone(),
            settings.clone(),
            o.models.clone(),
        ));
        let mut o = o;
        o.models = Arc::new(routing::Routed {
            inner: o.models.clone(),
            router: router.clone(),
        });
        // The memory store is opened once, by this process only (spec: memory-graph-store).
        let engine = settings.current().memory.engine;
        let graph = memory::open_graph(&o.data_dir, engine)?;
        tracing::info!(engine = engine.as_str(), "memory store opened");
        let memory = Arc::new(memory::Memory::open(
            graph,
            &o.cache_dir,
            store.clone(),
            o.clock.clone(),
        )?);
        // Memory tools need the opened store, so they join the registry here.
        // The temporal engine reads the clock, settings, memory rules and the model client.
        let time = Arc::new(temporal::TimeCtx {
            clock: o.clock.clone(),
            settings: settings.clone(),
            memory: memory.clone(),
            models: o.models.clone(),
        });
        let modules = Arc::new(modules::ModuleRegistry::builtin());
        let calendar = Arc::new(calendar::Calendar::new(
            store.clone(),
            time.clone(),
            o.calendar.clone(),
        ));
        let people = people::People::new(
            memory.clone(),
            store.clone(),
            time.clone(),
            calendar.clone(),
        );
        let inbox = Arc::new(inbox::Inbox::new(
            store.clone(),
            time.clone(),
            modules.clone(),
            o.data_dir.clone(),
        ));
        let task_events = tasks::TaskEvents::default();
        let clarify = Arc::new(clarify::Clarify::new(
            inbox.clone(),
            store.clone(),
            time.clone(),
            task_events.clone(),
        ));
        let tasks = Arc::new(tasks::Tasks::new(
            store.clone(),
            time.clone(),
            inbox.clone(),
            task_events,
        ));
        let telegram = Arc::new(telegram::Telegram::new(
            o.telegram.clone(),
            store.clone(),
            settings.clone(),
            inbox.clone(),
        ));
        let channel: Arc<dyn brief::BriefChannel> = o
            .brief_telegram
            .clone()
            .unwrap_or_else(|| Arc::new(telegram::TelegramChannel(telegram.clone())));
        let briefs = Arc::new(brief::Briefs::new(
            store.clone(),
            time.clone(),
            inbox.clone(),
            calendar.clone(),
            channel.clone(),
        ));
        telegram.set_briefs(&briefs);
        let goals = Arc::new(goals::Goals::new(
            store.clone(),
            time.clone(),
            modules.clone(),
            tasks.clone(),
        ));
        briefs.set_goals(&goals);
        let reviews = Arc::new(review::Reviews::new(
            store.clone(),
            time.clone(),
            modules.clone(),
            review::Parts {
                tasks: tasks.clone(),
                calendar: calendar.clone(),
                goals: goals.clone(),
                telegram: channel.clone(),
            },
        ));
        let plans = Arc::new(plans::Plans::new(
            store.clone(),
            time.clone(),
            tasks.clone(),
            goals.clone(),
            calendar.clone(),
            people.clone(),
        ));
        let scheduler = Arc::new(scheduler::Scheduler::new(
            store.clone(),
            time.clone(),
            modules.clone(),
            briefs.clone(),
        ));
        scheduler.set_reviews(&reviews);
        let reminders = Arc::new(reminders::Reminders::new(
            store.clone(),
            time.clone(),
            modules.clone(),
            goals.clone(),
            channel.clone(),
        ));
        scheduler.set_reminders(&reminders);
        briefs.set_reminders(&reminders);
        let workspaces = Arc::new(workspaces::Workspaces::new(
            store.clone(),
            memory.clone(),
            settings.clone(),
            time.clone(),
            workspaces::Dirs {
                data: o.data_dir.clone(),
                config: o.config_dir.clone(),
                cache: o.cache_dir.clone(),
                home: lh_platform::paths::home(),
            },
        ));
        let files = Arc::new(files::Files::new(
            settings.clone(),
            workspaces.clone(),
            files::Dirs {
                data: o.data_dir.clone(),
                config: o.config_dir.clone(),
                cache: o.cache_dir.clone(),
                home: lh_platform::paths::home(),
            },
            o.clock.clone(),
        ));
        let skills = Arc::new(skills::Skills::new(
            o.data_dir.join("skills"),
            lh_platform::paths::home(),
            o.clock.clone(),
            workspaces.clone(),
        ));
        router.set_workspaces(&workspaces);
        let mcp = mcp_client::McpClients::new(
            o.config_dir.clone(),
            lh_platform::paths::home(),
            o.telegram.secrets.clone(),
            workspaces.clone(),
        );
        let piper = speech::piper::Piper::new(
            &o.cache_dir,
            o.piper_catalog
                .clone()
                .unwrap_or_else(speech::piper::Catalog::builtin),
        );
        let speaker = speech::Speaker::new(
            Arc::new(speech::LocalEngine {
                system: o.speech.clone().unwrap_or_else(|| {
                    Arc::new(speech::SystemEngine::new(settings.clone())) as Arc<dyn speech::Engine>
                }),
                piper: piper.clone(),
            }),
            settings.clone(),
        );
        speaker.set_piper(piper);
        speaker.set_router(&router);
        let tools = match Arc::try_unwrap(o.tools) {
            Ok(r) => {
                for (name, module, part) in r.scoped() {
                    let known = modules.get(&module).is_some_and(|m| {
                        part.as_deref()
                            .is_none_or(|p| m.parts.iter().any(|x| x.id == p))
                    });
                    if !known {
                        tracing::warn!(tool = %name, module = %module, "tool scoped to an unknown module or part; it is never offered");
                    }
                }
                // Settings tools describe module toggles with every module tool; the list is
                // filled below, once the registry is complete.
                let scoped = Arc::new(std::sync::OnceLock::new());
                let st = Arc::new(tools::settings::SettingsTools {
                    settings: settings.clone(),
                    modules: modules.clone(),
                    scoped: scoped.clone(),
                    extra: Arc::new(settings_api::daemon_checks(o.models.clone())),
                });
                let full = Arc::new(tools::time::register(
                    r.with(Arc::new(tools::memory::Remember::new(memory.clone())))
                        .with(Arc::new(tools::memory::Forget::new(memory.clone())))
                        .with(Arc::new(tools::memory::Search::new(memory.clone())))
                        .with(Arc::new(tools::people::PeopleSearch(people.clone())))
                        .with(Arc::new(tools::people::PersonShow(people.clone())))
                        .with(Arc::new(tools::people::InteractionAdd(people.clone())))
                        .with(Arc::new(tools::settings::SettingsGet(st.clone())))
                        .with(Arc::new(tools::settings::SettingsChange(st)))
                        .with(Arc::new(tools::reminders::ReminderAdd(reminders.clone())))
                        .with(Arc::new(tools::projects::ProjectList(workspaces.clone())))
                        .with(Arc::new(tools::projects::ProjectCreate(workspaces.clone())))
                        .with(Arc::new(tools::skills::SkillRead(skills.clone())))
                        .with(Arc::new(tools::speech::Speak(speaker.clone())))
                        .with(Arc::new(files::tools::FilesSearch(files.clone())))
                        .with(Arc::new(files::tools::OfficeRead {
                            env: o.fs_env.clone(),
                            files: files.clone(),
                        }))
                        .with(Arc::new(files::tools::OfficeSearch {
                            env: o.fs_env.clone(),
                            files: files.clone(),
                        }))
                        .with(Arc::new(files::office_edit::OfficeEdit::new(
                            o.fs_env.clone(),
                            &o.data_dir,
                            &o.cache_dir,
                        )))
                        .with_in(
                            calendar::MODULE,
                            None,
                            Arc::new(tools::calendar::CalendarEvents(calendar.clone())),
                        )
                        .with_in(
                            inbox::MODULE,
                            None,
                            Arc::new(tools::inbox::InboxAdd(inbox.clone())),
                        )
                        .with_in(
                            inbox::MODULE,
                            None,
                            Arc::new(tools::clarify::InboxList(clarify.clone())),
                        )
                        .with_in(
                            inbox::MODULE,
                            None,
                            Arc::new(tools::clarify::InboxClarify(clarify.clone())),
                        )
                        .with_in(
                            inbox::MODULE,
                            None,
                            Arc::new(tools::clarify::InboxProcess(clarify.clone())),
                        )
                        .with_in(
                            inbox::MODULE,
                            None,
                            Arc::new(tools::tasks::TasksNow(tasks.clone())),
                        )
                        .with_in(
                            inbox::MODULE,
                            None,
                            Arc::new(tools::tasks::TasksList(tasks.clone())),
                        )
                        .with_in(
                            inbox::MODULE,
                            None,
                            Arc::new(tools::tasks::TaskAdd(tasks.clone())),
                        )
                        .with_in(
                            inbox::MODULE,
                            None,
                            Arc::new(tools::tasks::TaskUpdate(tasks.clone())),
                        )
                        .with_in(
                            inbox::MODULE,
                            None,
                            Arc::new(tools::diagram::DiagramData {
                                tasks: tasks.clone(),
                                goals: goals.clone(),
                            }),
                        )
                        .with_in(
                            inbox::MODULE,
                            None,
                            Arc::new(tools::plan::PlanLinkPropose(plans.clone())),
                        )
                        .with_in(
                            goals::MODULE,
                            Some(goals::PART),
                            Arc::new(tools::goals::GoalsList(goals.clone())),
                        )
                        .with_in(
                            goals::MODULE,
                            Some(goals::PART),
                            Arc::new(tools::goals::GoalCheckin(goals.clone())),
                        )
                        .with_in(
                            goals::MODULE,
                            Some(goals::PART),
                            Arc::new(tools::goals::GoalAnalyze(goals.clone())),
                        )
                        .with_in(
                            goals::MODULE,
                            Some(goals::PART),
                            Arc::new(tools::goals::GoalReflect(goals.clone())),
                        ),
                    time.clone(),
                ));
                let _ = scoped.set(full.scoped());
                full
            }
            Err(shared) => {
                tracing::warn!("tool registry is shared; memory tools not registered");
                shared
            }
        };
        tools.set_source(mcp.clone());
        let threads = Threads::new(
            store,
            o.models,
            tools,
            settings.clone(),
            memory,
            time,
            modules,
        );
        threads.set_reverter(undo::Reverter {
            inbox: Some(inbox.clone()),
            tasks: Some(tasks.clone()),
            reminders: Some(reminders.clone()),
            goals: Some(goals.clone()),
            people: Some(people.clone()),
            memory: Some(threads.memory().clone()),
            office_versions: Some(lh_office::edit::versions_dir(&o.data_dir)),
            plans: Some(plans.clone()),
        });
        people.set_threads(&threads);
        briefs.set_people(&people);
        reviews.set_people(&people);
        if let Err(e) = people.migrate_now() {
            tracing::warn!("people: entity name migration failed: {e}");
        }
        if tokio::runtime::Handle::try_current().is_ok() {
            people.spawn();
        }
        telegram.set_threads(&threads);
        let voice = voice::Voice::new(
            o.cache_dir.clone(),
            settings.clone(),
            router.clone(),
            o.stt_engine.clone().unwrap_or_else(voice::default_engine),
            o.stt_models_url.clone(),
            o.stt_catalog.clone(),
        );
        voice.set_vocabulary_sources(&people, &workspaces);
        telegram.set_voice(&voice, &speaker);
        threads.set_skills(skills.clone());
        threads.set_speaker(speaker.clone());
        threads.set_router(router.clone());
        router.set_threads(&threads);
        threads.set_sources(composer::Sources {
            tasks: tasks.clone(),
            calendar: calendar.clone(),
            fs: o.fs_env.clone(),
            people: Some(people.clone()),
        });
        let backup = backup::Backup::new(threads.clone(), o.data_dir.clone(), o.config_dir.clone());
        if tokio::runtime::Handle::try_current().is_ok() {
            backup.spawn();
        } else {
            tracing::warn!("no async runtime: automatic memory backup is off");
        }
        if tokio::runtime::Handle::try_current().is_ok() {
            workspaces.spawn();
            files.spawn();
        }
        if tokio::runtime::Handle::try_current().is_ok() {
            calendar_live::spawn(&calendar);
            threads::spawn_purge(&threads);
            people::spawn_purge(&people);
        }
        if o.run_scheduler {
            if tokio::runtime::Handle::try_current().is_ok() {
                scheduler.spawn();
            } else {
                tracing::warn!("no async runtime: the scheduler is off");
            }
        }
        if o.run_telegram {
            if tokio::runtime::Handle::try_current().is_ok() {
                telegram.spawn();
            } else {
                tracing::warn!("no async runtime: the Telegram bot is off");
            }
        }
        let codex = Arc::new(codex::Codex::new(
            o.config_dir.clone(),
            o.data_dir.clone(),
            lh_platform::paths::home(),
            o.codex_user_dir
                .clone()
                .unwrap_or_else(|| lh_platform::paths::codex_user_dir(&lh_platform::paths::home())),
            workspaces.clone(),
            router.clone(),
            o.codex_auth.clone(),
        ));
        Ok(Daemon {
            plans,
            voice,
            auth: auth_api::AuthState::new(o.chatgpt.clone(), o.open_url.clone()),
            codex,
            router,
            speaker,
            mcp,
            skills,
            files,
            workspaces,
            reminders,
            reviews,
            telegram,
            briefs,
            scheduler,
            threads,
            backup,
            inbox,
            clarify,
            tasks,
            goals,
            token: Arc::from(token),
            started: Instant::now(),
            calendar,
            people,
        })
    }

    /// The local API token (for in-process clients and tests).
    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn threads(&self) -> &Arc<Threads> {
        &self.threads
    }

    pub fn backup(&self) -> &Arc<backup::Backup> {
        &self.backup
    }

    pub fn calendar(&self) -> &Arc<calendar::Calendar> {
        &self.calendar
    }

    pub fn people(&self) -> &Arc<people::People> {
        &self.people
    }

    pub fn inbox(&self) -> &Arc<inbox::Inbox> {
        &self.inbox
    }

    pub fn clarify(&self) -> &Arc<clarify::Clarify> {
        &self.clarify
    }

    pub fn tasks(&self) -> &Arc<tasks::Tasks> {
        &self.tasks
    }

    pub fn goals(&self) -> &Arc<goals::Goals> {
        &self.goals
    }

    pub fn briefs(&self) -> &Arc<brief::Briefs> {
        &self.briefs
    }

    pub fn scheduler(&self) -> &Arc<scheduler::Scheduler> {
        &self.scheduler
    }

    pub fn telegram(&self) -> &Arc<telegram::Telegram> {
        &self.telegram
    }

    pub fn reviews(&self) -> &Arc<review::Reviews> {
        &self.reviews
    }

    pub fn reminders(&self) -> &Arc<reminders::Reminders> {
        &self.reminders
    }

    pub fn workspaces(&self) -> &Arc<workspaces::Workspaces> {
        &self.workspaces
    }

    pub fn speaker(&self) -> &Arc<speech::Speaker> {
        &self.speaker
    }

    pub fn files(&self) -> &Arc<files::Files> {
        &self.files
    }

    /// Before exit: commit a scheduled memory backup (best effort, at most 10 s).
    pub async fn shutdown(&self) {
        self.telegram.stop();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(10), self.backup.flush()).await;
    }

    /// The HTTP router with authentication. `/v1/health` lists the feature groups merged here
    /// (spec: daemon-health, "Feature list"), so the list follows the compiled routes.
    pub fn router(&self) -> Router {
        use lh_proto::compat as f;
        let core = api::routes()
            .merge(models::routes())
            .merge(settings_api::routes())
            .merge(memory_api::routes())
            .merge(insights_api::routes())
            .with_state(self.threads.clone());
        let features = Features::new(core)
            .add(
                &[f::BACKUP],
                backup_api::routes().with_state(self.backup.clone()),
            )
            .add(
                &[f::CALENDAR],
                calendar_api::routes().with_state(self.calendar.clone()),
            )
            .add(
                &[f::INBOX],
                inbox_api::routes().with_state(self.inbox.clone()),
            )
            .add(
                &[f::CLARIFY],
                clarify_api::routes().with_state(self.clarify.clone()),
            )
            .add(
                &[f::TASKS],
                tasks_api::routes().with_state(self.tasks.clone()),
            )
            .add(
                &[f::GOALS],
                goals_api::routes().with_state(self.goals.clone()),
            )
            .add(
                &[f::BRIEFS],
                brief_api::routes().with_state(brief_api::BriefState {
                    briefs: self.briefs.clone(),
                    scheduler: self.scheduler.clone(),
                }),
            )
            // the Telegram chat runs inside the bot these routes pair and test
            .add(
                &[f::TELEGRAM, f::TELEGRAM_CHAT],
                telegram_api::routes().with_state(self.telegram.clone()),
            )
            .add(
                &[f::REVIEWS],
                review_api::routes().with_state(self.reviews.clone()),
            )
            .add(
                &[f::REMINDERS],
                reminders_api::routes().with_state(self.reminders.clone()),
            )
            .add(
                &[f::WORKSPACES],
                workspaces_api::routes().with_state(self.workspaces.clone()),
            )
            .add(
                &[f::FILES],
                files_api::routes().with_state(self.files.clone()),
            )
            .add(
                &[f::SKILLS],
                skills_api::routes().with_state(self.skills.clone()),
            )
            .add(
                &[f::MCP_CLIENT],
                mcp_client_api::routes().with_state(self.mcp.clone()),
            )
            .add(
                &[f::ROUTING],
                routing_api::routes().with_state(self.router.clone()),
            )
            .add(
                &[f::CODE],
                codex_api::routes().with_state(self.codex.clone()),
            )
            .add(
                &[f::PEOPLE],
                people_api::routes().with_state(self.people.clone()),
            )
            .add(
                &[f::COMPOSER],
                api::composer_routes().with_state(self.threads.clone()),
            )
            .add(
                &[f::SECRETS, f::SECRET_VAULT],
                secrets_api::routes()
                    .with_state(secrets_api::SecretsState::new(self.telegram.clone())),
            )
            .add(
                &[f::SEARCH_ALL],
                search_all::routes().with_state(search_all::SearchAllState {
                    threads: self.threads.clone(),
                    files: self.files.clone(),
                }),
            )
            .add(
                &[f::CHATGPT_LOGIN],
                auth_api::routes().with_state(self.auth.clone()),
            )
            .add(
                &[f::THREAD_ORGANIZATION],
                api::organization_routes().with_state(self.threads.clone()),
            )
            .add(
                &[f::UNDO],
                undo_api::routes().with_state(self.threads.clone()),
            )
            .add(
                &[f::SPEECH],
                speech_api::routes().with_state(self.speaker.clone()),
            )
            .add(
                &[f::VOICE_INPUT],
                voice_api::routes().with_state(self.voice.clone()),
            )
            // `/v1/speech/voices/download` is routed with the speech routes above
            .add(&[f::NEURAL_VOICES], Router::new())
            .add(
                &[f::PLAN],
                plan_api::plan_routes().with_state(self.plans.clone()),
            )
            .add(
                &[f::FLOWS],
                plan_api::flow_routes().with_state(self.plans.clone()),
            );
        let health = Router::new()
            .route("/v1/health", get(health))
            .with_state(HealthState {
                started: self.started,
                features: Arc::new(features.names),
            });
        features
            .router
            .merge(health)
            .fallback(not_found)
            .layer(axum::middleware::from_fn_with_state(
                self.threads.settings().clone(),
                hints::localize,
            ))
            .layer(axum::middleware::from_fn_with_state(
                self.token.clone(),
                auth::middleware,
            ))
    }
}

/// Routers merged so far and the feature groups they serve.
struct Features {
    router: Router,
    names: Vec<&'static str>,
}

impl Features {
    fn new(router: Router) -> Features {
        Features {
            router,
            names: vec![],
        }
    }

    /// Merge `routes`, which serve the feature groups `names`.
    fn add(mut self, names: &[&'static str], routes: Router) -> Features {
        self.router = self.router.merge(routes);
        self.names.extend_from_slice(names);
        self
    }
}

#[derive(Clone)]
struct HealthState {
    started: Instant,
    features: Arc<Vec<&'static str>>,
}

async fn health(State(s): State<HealthState>) -> Json<Health> {
    Json(Health {
        status: "ok".into(),
        version: lh_core::VERSION.into(),
        api: API_VERSION,
        os: lh_core::os_name().into(),
        uptime_s: s.started.elapsed().as_secs(),
        features: s.features.iter().map(|f| f.to_string()).collect(),
    })
}

async fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(ApiError::new("not_found", lh_proto::compat::UNKNOWN_ROUTE)),
    )
        .into_response()
}

/// Parse and validate the listen address. Only loopback is allowed until remote access has auth.
pub fn parse_listen(s: &str) -> anyhow::Result<SocketAddr> {
    let addr: SocketAddr = s
        .parse()
        .map_err(|e| anyhow::anyhow!("invalid listen address '{s}': {e} (expected ip:port)"))?;
    if !addr.ip().is_loopback() {
        anyhow::bail!(
            "refusing to listen on {addr}: remote access requires authentication, \
             which is not available yet; use 127.0.0.1"
        );
    }
    Ok(addr)
}

/// Bind the listener, with an error that names the address.
pub async fn bind(addr: SocketAddr) -> anyhow::Result<TcpListener> {
    TcpListener::bind(addr)
        .await
        .map_err(|e| anyhow::anyhow!("cannot listen on {addr}: {e}"))
}

/// Serve `app` (usually [`Daemon::router`]) on an already bound listener until `shutdown`
/// resolves.
pub async fn serve(
    listener: TcpListener,
    app: Router,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_accepted() {
        assert!(parse_listen("127.0.0.1:38470").is_ok());
        assert!(parse_listen("[::1]:38470").is_ok());
    }

    #[test]
    fn non_loopback_refused() {
        let e = parse_listen("0.0.0.0:38470").unwrap_err().to_string();
        assert!(e.contains("authentication"), "{e}");
    }

    #[test]
    fn garbage_refused() {
        assert!(parse_listen("localhost").is_err());
    }
}
