//! Turns: one runner task per thread with a queue, stop, live fan-out (spec: threads; design §4, §5, §8).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event, Message, Part};
use lh_proto::{EventKind, Thread, ThreadEvent, ThreadStatus, TokenUsage};
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

use crate::settings::Settings;
use crate::store::{Store, StoreError};

/// The model side of a turn: one streamed chat call. `lh_models::Client` in production, a
/// scripted fake in tests.
pub trait ModelClient: Send + Sync {
    fn stream(&self, req: ChatRequest) -> BoxStream<'static, Event>;
}

impl ModelClient for lh_models::Client {
    fn stream(&self, req: ChatRequest) -> BoxStream<'static, Event> {
        lh_models::Client::stream(self, req)
    }
}

/// Live item for stream subscribers: committed events and ephemeral text deltas.
#[derive(Debug, Clone, PartialEq)]
pub enum Live {
    Committed(ThreadEvent),
    Delta { turn_id: String, text: String },
}

/// Capacity of each thread's broadcast channel; slower subscribers recover from the journal.
const LIVE_CAPACITY: usize = 256;

#[derive(Debug)]
pub enum ThreadsError {
    NotFound(String),
    InvalidRequest(String),
    Internal(String),
}

impl From<StoreError> for ThreadsError {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::NotFound(id) => ThreadsError::NotFound(id),
            StoreError::Db(m) => ThreadsError::Internal(m),
        }
    }
}

impl std::fmt::Display for ThreadsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ThreadsError::NotFound(id) => write!(f, "thread {id} not found"),
            ThreadsError::InvalidRequest(m) | ThreadsError::Internal(m) => f.write_str(m),
        }
    }
}

pub type Result<T, E = ThreadsError> = std::result::Result<T, E>;

struct Run {
    user_seq: u64,
    model: String,
    epoch: u64,
}

#[derive(Default)]
struct Control {
    /// Bumped by every stop; queued runs from an older epoch are dropped.
    epoch: u64,
    current: Option<CancellationToken>,
}

/// Per-thread runtime: queue, live channel, stop control.
pub struct Runner {
    tx: mpsc::UnboundedSender<Run>,
    live: broadcast::Sender<Live>,
    control: Mutex<Control>,
    /// Serializes append + broadcast so subscribers see committed events in seq order.
    append_lock: tokio::sync::Mutex<()>,
}

impl Runner {
    pub fn subscribe(&self) -> broadcast::Receiver<Live> {
        self.live.subscribe()
    }
}

pub struct Threads {
    store: Store,
    models: Arc<dyn ModelClient>,
    settings: Settings,
    runners: Mutex<HashMap<String, Arc<Runner>>>,
}

impl Threads {
    pub fn new(store: Store, models: Arc<dyn ModelClient>, settings: Settings) -> Arc<Threads> {
        Arc::new(Threads {
            store,
            models,
            settings,
            runners: Mutex::new(HashMap::new()),
        })
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The runner of a thread, started on first use (the thread must exist).
    pub fn runner(self: &Arc<Self>, thread_id: &str) -> Arc<Runner> {
        let mut map = self.runners.lock().expect("runners");
        if let Some(r) = map.get(thread_id) {
            return r.clone();
        }
        let (tx, rx) = mpsc::unbounded_channel();
        let (live, _) = broadcast::channel(LIVE_CAPACITY);
        let r = Arc::new(Runner {
            tx,
            live,
            control: Mutex::new(Control::default()),
            append_lock: tokio::sync::Mutex::new(()),
        });
        map.insert(thread_id.to_string(), r.clone());
        tokio::spawn(run_loop(self.clone(), thread_id.to_string(), r.clone(), rx));
        r
    }

    pub async fn create(&self, title: Option<String>) -> Result<Thread> {
        Ok(self
            .store
            .call(move |db| db.create_thread(title.as_deref()))
            .await?)
    }

    pub async fn get(&self, id: &str) -> Result<Thread> {
        let id = id.to_string();
        Ok(self.store.call(move |db| db.get_thread(&id)).await?)
    }

    pub async fn list(&self) -> Result<Vec<Thread>> {
        Ok(self.store.call(|db| db.list_threads()).await?)
    }

    pub async fn events_after(&self, id: &str, after: u64) -> Result<Vec<ThreadEvent>> {
        let id = id.to_string();
        Ok(self
            .store
            .call(move |db| db.events_after(&id, after))
            .await?)
    }

    /// Append an event and publish it to live subscribers, in seq order.
    async fn append(
        &self,
        runner: &Runner,
        thread_id: &str,
        kind: EventKind,
    ) -> Result<ThreadEvent> {
        let _g = runner.append_lock.lock().await;
        let id = thread_id.to_string();
        let ev = self.store.call(move |db| db.append(&id, &kind)).await?;
        let _ = runner.live.send(Live::Committed(ev.clone()));
        Ok(ev)
    }

    /// Append a `user_message` and queue a turn. Returns the message's seq.
    pub async fn post(
        self: &Arc<Self>,
        thread_id: &str,
        text: String,
        model: Option<String>,
    ) -> Result<u64> {
        if text.trim().is_empty() {
            return Err(ThreadsError::InvalidRequest(
                "`text` must not be empty".into(),
            ));
        }
        let model = match model.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()) {
            Some(m) => m,
            None => self.settings.default_model().ok_or_else(|| {
                ThreadsError::InvalidRequest(format!(
                    "no model given and `default_model` is not set; pass a model (e.g. `lh chat -m chatgpt/gpt-6-luna`) or add `default_model: <provider>/<model>` to {}",
                    self.settings.path().display()
                ))
            })?,
        };
        self.get(thread_id).await?;
        let runner = self.runner(thread_id);
        let epoch = runner.control.lock().expect("control").epoch;
        let ev = self
            .append(&runner, thread_id, EventKind::UserMessage { text })
            .await?;
        let _ = runner.tx.send(Run {
            user_seq: ev.seq,
            model,
            epoch,
        });
        Ok(ev.seq)
    }

    /// Cancel the running turn and drop queued ones. Returns whether a turn was running.
    pub async fn stop(self: &Arc<Self>, thread_id: &str) -> Result<bool> {
        self.get(thread_id).await?;
        let runner = self.runner(thread_id);
        let mut c = runner.control.lock().expect("control");
        c.epoch += 1;
        Ok(match c.current.take() {
            Some(t) => {
                t.cancel();
                true
            }
            None => false,
        })
    }

    async fn set_status(&self, thread_id: &str, s: ThreadStatus) -> Result<()> {
        let id = thread_id.to_string();
        Ok(self.store.call(move |db| db.set_status(&id, s)).await?)
    }
}

async fn run_loop(
    threads: Arc<Threads>,
    thread_id: String,
    runner: Arc<Runner>,
    mut rx: mpsc::UnboundedReceiver<Run>,
) {
    while let Some(run) = rx.recv().await {
        let token = {
            let mut c = runner.control.lock().expect("control");
            if run.epoch != c.epoch {
                continue; // queued before a stop
            }
            let t = CancellationToken::new();
            c.current = Some(t.clone());
            t
        };
        if let Err(e) = run_turn(&threads, &thread_id, &runner, &run, &token).await {
            tracing::error!(thread = %thread_id, "turn failed internally: {e}");
        }
        runner.control.lock().expect("control").current = None;
        if let Err(e) = threads.set_status(&thread_id, ThreadStatus::Idle).await {
            tracing::error!(thread = %thread_id, "cannot set thread idle: {e}");
        }
    }
}

/// Conversation history for the turn answering `user_seq`: every user message up to it, each
/// followed by the assistant message of the turn that answered it (design §8).
pub fn history(events: &[ThreadEvent], user_seq: u64) -> Vec<Message> {
    let mut answer_turn: HashMap<&str, u64> = HashMap::new();
    let mut answers: BTreeMap<u64, &str> = BTreeMap::new();
    for e in events {
        match &e.kind {
            EventKind::TurnStarted {
                turn_id, user_seq, ..
            } => {
                answer_turn.insert(turn_id, *user_seq);
            }
            EventKind::AssistantMessage { turn_id, text, .. } => {
                if let Some(u) = answer_turn.get(turn_id.as_str()) {
                    answers.insert(*u, text);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for e in events {
        if let EventKind::UserMessage { text } = &e.kind
            && e.seq <= user_seq
        {
            out.push(Message::user(text));
            if let Some(a) = answers.get(&e.seq)
                && !a.is_empty()
            {
                out.push(Message::assistant(vec![Part::Text(a.to_string())]));
            }
        }
    }
    out
}

async fn run_turn(
    threads: &Arc<Threads>,
    thread_id: &str,
    runner: &Runner,
    run: &Run,
    token: &CancellationToken,
) -> Result<()> {
    let turn_id = uuid::Uuid::now_v7().to_string();
    {
        let (tid, id, model, seq) = (
            turn_id.clone(),
            thread_id.to_string(),
            run.model.clone(),
            run.user_seq,
        );
        threads
            .store
            .call(move |db| {
                db.insert_turn(&tid, &id, &model, seq)?;
                db.set_status(&id, ThreadStatus::Running)
            })
            .await?;
    }
    threads
        .append(
            runner,
            thread_id,
            EventKind::TurnStarted {
                turn_id: turn_id.clone(),
                model: run.model.clone(),
                user_seq: run.user_seq,
            },
        )
        .await?;
    let events = threads.events_after(thread_id, 0).await?;
    let req = ChatRequest {
        model: run.model.clone(),
        messages: history(&events, run.user_seq),
        ..ChatRequest::default()
    };

    let mut stream = threads.models.stream(req);
    let mut text = String::new();
    let mut usage = TokenUsage::default();
    enum End {
        Done(String),
        Failed(String, String),
        Stopped,
    }
    let end = loop {
        let ev = tokio::select! {
            biased;
            _ = token.cancelled() => break End::Stopped,
            ev = stream.next() => ev,
        };
        match ev {
            Some(Event::TextDelta(t)) => {
                text.push_str(&t);
                let _ = runner.live.send(Live::Delta {
                    turn_id: turn_id.clone(),
                    text: t,
                });
            }
            Some(Event::ToolCall(c)) => {
                tracing::warn!(tool = %c.name, "tool call ignored (no tools until add-agent-loop)")
            }
            Some(Event::Usage(u)) => {
                usage = TokenUsage {
                    input_tokens: u.input_tokens,
                    output_tokens: u.output_tokens,
                }
            }
            Some(Event::Done(r)) => break End::Done(r.as_str().to_string()),
            Some(Event::Error(e)) => break End::Failed(e.kind.as_str().to_string(), e.message),
            None => {
                break End::Failed(
                    "server".into(),
                    "model stream ended without a result".into(),
                );
            }
        }
    };
    drop(stream); // cancels the HTTP request when stopped

    let partial = !matches!(end, End::Done(_));
    if !text.is_empty() || !partial {
        threads
            .append(
                runner,
                thread_id,
                EventKind::AssistantMessage {
                    turn_id: turn_id.clone(),
                    text,
                    partial,
                },
            )
            .await?;
    }
    let (kind, status) = match end {
        End::Done(stop_reason) => (
            EventKind::TurnFinished {
                turn_id: turn_id.clone(),
                stop_reason,
                usage,
            },
            "finished",
        ),
        End::Failed(class, message) => (
            EventKind::TurnFailed {
                turn_id: turn_id.clone(),
                class,
                message,
            },
            "failed",
        ),
        End::Stopped => (
            EventKind::TurnStopped {
                turn_id: turn_id.clone(),
            },
            "stopped",
        ),
    };
    threads.append(runner, thread_id, kind).await?;
    threads
        .store
        .call(move |db| db.finish_turn(&turn_id, status))
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(seq: u64, kind: EventKind) -> ThreadEvent {
        ThreadEvent {
            seq,
            ts: String::new(),
            kind,
        }
    }

    #[test]
    fn history_pairs_answers_with_their_question() {
        // m1, turn1 started, m2 (queued), answer1, finished1, turn2 started → for turn 2
        let events = vec![
            ev(1, EventKind::UserMessage { text: "q1".into() }),
            ev(
                2,
                EventKind::TurnStarted {
                    turn_id: "t1".into(),
                    model: "m".into(),
                    user_seq: 1,
                },
            ),
            ev(3, EventKind::UserMessage { text: "q2".into() }),
            ev(
                4,
                EventKind::AssistantMessage {
                    turn_id: "t1".into(),
                    text: "a1".into(),
                    partial: false,
                },
            ),
            ev(5, EventKind::UserMessage { text: "q3".into() }),
        ];
        let h = history(&events, 3);
        let texts: Vec<_> = h
            .iter()
            .map(|m| match &m.parts[0] {
                Part::Text(t) => (m.role, t.as_str()),
                _ => unreachable!(),
            })
            .collect();
        use lh_models::Role::*;
        assert_eq!(texts, [(User, "q1"), (Assistant, "a1"), (User, "q2")]);
    }
}
