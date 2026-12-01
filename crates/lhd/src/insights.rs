//! Usage and cost, activity, permissions (spec: daemon-insights). Everything is folded from
//! the thread journal; cost is computed in code from `usage.prices`.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use jiff::tz::TimeZone;
use lh_proto::{
    ActivityList, DayUsage, EventKind, ModelUsage, PermissionsView, ThreadGrant, TurnSummary,
    UsageReport, UsageTotals,
};

use crate::settings::Price;
use crate::store::format_ts;
use crate::store::insights::{FinishedTurn, ThreadSlice};
use crate::threads::{Result, Threads, grants_in_force};

pub const USAGE_DAYS_DEFAULT: u32 = 30;
pub const USAGE_DAYS_MAX: u32 = 366;
pub const ACTIVITY_DEFAULT: usize = 50;
pub const ACTIVITY_MAX: usize = 500;

/// USD for `input`/`output` tokens at `price` (per million tokens).
pub fn cost(price: &Price, input: u64, output: u64) -> f64 {
    (input as f64 * price.input + output as f64 * price.output) / 1_000_000.0
}

fn add(t: &mut UsageTotals, input: u64, output: u64, cost: Option<f64>) {
    t.turns += 1;
    t.input_tokens += input;
    t.output_tokens += output;
    if let Some(c) = cost {
        t.cost_usd = Some(t.cost_usd.unwrap_or(0.0) + c);
    }
}

/// Local date (`YYYY-MM-DD`) of a stored timestamp in `tz`.
fn local_date(ts: &str, tz: &TimeZone) -> Option<String> {
    let t: jiff::Timestamp = ts.parse().ok()?;
    Some(t.to_zoned_datetime(tz.clone()).date().to_string())
}

/// Fold finished turns into a report for the window `from..=to` (local dates).
pub fn aggregate(
    turns: &[FinishedTurn],
    prices: &HashMap<String, Price>,
    tz: &TimeZone,
    days: u32,
    from: String,
    to: String,
) -> UsageReport {
    let mut models: BTreeMap<String, UsageTotals> = BTreeMap::new();
    let mut per_day: BTreeMap<String, UsageTotals> = BTreeMap::new();
    let mut total = UsageTotals::default();
    for t in turns {
        let Some(date) = local_date(&t.ts, tz) else {
            continue;
        };
        if date < from || date > to {
            continue;
        }
        let input = t.usage.input_tokens.unwrap_or(0);
        let output = t.usage.output_tokens.unwrap_or(0);
        let c = prices.get(&t.model).map(|p| cost(p, input, output));
        add(models.entry(t.model.clone()).or_default(), input, output, c);
        add(per_day.entry(date).or_default(), input, output, c);
        add(&mut total, input, output, c);
    }
    let unpriced = models
        .keys()
        .filter(|m| !prices.contains_key(*m))
        .cloned()
        .collect();
    let mut models: Vec<ModelUsage> = models
        .into_iter()
        .map(|(model, totals)| ModelUsage { model, totals })
        .collect();
    models.sort_by(|a, b| {
        (b.totals.input_tokens + b.totals.output_tokens)
            .cmp(&(a.totals.input_tokens + a.totals.output_tokens))
            .then(a.model.cmp(&b.model))
    });
    UsageReport {
        days,
        from,
        to,
        models,
        per_day: per_day
            .into_iter()
            .map(|(date, totals)| DayUsage { date, totals })
            .collect(),
        total,
        unpriced,
    }
}

/// `GET /v1/usage?days=`: the last `days` local days, today included.
pub async fn usage(t: &Arc<Threads>, days: u32) -> Result<UsageReport> {
    let days = days.clamp(1, USAGE_DAYS_MAX);
    let tz = t.time().zone();
    let now = t.time().now();
    let today = now.date();
    let first = today
        .checked_sub(jiff::Span::new().days(i64::from(days) - 1))
        .unwrap_or(today);
    let since = first
        .to_zoned_datetime(tz.clone())
        .map(|z| format_ts(z.timestamp().as_microsecond()))
        .unwrap_or_else(|_| format_ts(0));
    let turns = t.store().call(move |db| db.finished_turns(&since)).await?;
    let prices = t.settings().current().usage.price_table();
    Ok(aggregate(
        &turns,
        &prices,
        &tz,
        days,
        first.to_string(),
        today.to_string(),
    ))
}

/// Summaries of the turns started in `slices`, newest first, at most `limit`.
pub fn summarize(
    slices: &[ThreadSlice],
    prices: &HashMap<String, Price>,
    limit: usize,
) -> Vec<TurnSummary> {
    let mut out: Vec<TurnSummary> = Vec::new();
    for s in slices {
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut mine: Vec<TurnSummary> = Vec::new();
        for e in &s.events {
            if let EventKind::TurnStarted { turn_id, model, .. } = &e.kind {
                index.insert(turn_id.clone(), mine.len());
                mine.push(TurnSummary {
                    thread_id: s.thread_id.clone(),
                    thread_title: s.title.clone(),
                    turn_id: turn_id.clone(),
                    model: model.clone(),
                    started_at: e.ts.clone(),
                    finished_at: None,
                    status: "running".into(),
                    error_class: None,
                    error: None,
                    tool_calls: 0,
                    approvals: 0,
                    input_tokens: None,
                    output_tokens: None,
                    cost_usd: None,
                });
                continue;
            }
            let Some(sum) = e
                .kind
                .turn_id()
                .and_then(|id| index.get(id))
                .map(|&i| &mut mine[i])
            else {
                continue;
            };
            match &e.kind {
                EventKind::ToolCall { .. } => sum.tool_calls += 1,
                EventKind::ApprovalRequested { .. } => sum.approvals += 1,
                EventKind::TurnFinished { usage, .. } => {
                    sum.status = "finished".into();
                    sum.finished_at = Some(e.ts.clone());
                    sum.input_tokens = usage.input_tokens;
                    sum.output_tokens = usage.output_tokens;
                    sum.cost_usd = prices.get(&sum.model).map(|p| {
                        cost(
                            p,
                            usage.input_tokens.unwrap_or(0),
                            usage.output_tokens.unwrap_or(0),
                        )
                    });
                }
                EventKind::TurnFailed { class, message, .. } => {
                    sum.status = if class == "interrupted" {
                        "interrupted".into()
                    } else {
                        "failed".into()
                    };
                    sum.finished_at = Some(e.ts.clone());
                    sum.error_class = Some(class.clone());
                    sum.error = Some(message.clone());
                }
                EventKind::TurnStopped { .. } => {
                    sum.status = "stopped".into();
                    sum.finished_at = Some(e.ts.clone());
                }
                _ => {}
            }
        }
        out.extend(mine);
    }
    out.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    out.truncate(limit);
    out
}

/// `GET /v1/activity?limit=`.
pub async fn activity(t: &Arc<Threads>, limit: usize) -> Result<ActivityList> {
    let limit = limit.clamp(1, ACTIVITY_MAX);
    let slices = t
        .store()
        .call(move |db| db.recent_turn_events(limit))
        .await?;
    let prices = t.settings().current().usage.price_table();
    Ok(ActivityList {
        turns: summarize(&slices, &prices, limit),
    })
}

/// `GET /v1/permissions`.
pub async fn permissions(t: &Arc<Threads>) -> Result<PermissionsView> {
    let slices = t.store().call(|db| db.grant_events()).await?;
    let mut grants: Vec<ThreadGrant> = slices
        .iter()
        .flat_map(|s| {
            grants_in_force(&s.events)
                .into_iter()
                .map(|(tool, seq, ts)| ThreadGrant {
                    thread_id: s.thread_id.clone(),
                    thread_title: s.title.clone(),
                    tool: tool.to_string(),
                    granted_at: ts.to_string(),
                    seq,
                })
        })
        .collect();
    grants.sort_by(|a, b| b.granted_at.cmp(&a.granted_at));
    Ok(PermissionsView {
        tools: t.tools().permissions(&t.active_modules()),
        grants,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lh_proto::{ThreadEvent, TokenUsage};

    fn turn(ts: &str, model: &str, input: u64, output: u64) -> FinishedTurn {
        FinishedTurn {
            ts: ts.into(),
            model: model.into(),
            usage: TokenUsage {
                input_tokens: Some(input),
                output_tokens: Some(output),
            },
        }
    }

    /// daemon-insights "Tokens and cost per model" (fold level).
    #[test]
    fn tokens_and_cost_per_model() {
        let tz = TimeZone::get("Europe/Moscow").unwrap();
        let prices = HashMap::from([(
            "fake/a".to_string(),
            Price {
                input: 2.0,
                output: 10.0,
            },
        )]);
        let turns = [
            turn("2026-11-30T20:00:00.000000Z", "fake/a", 1000, 500),
            // 23:30 UTC is already Dec 1 in Moscow
            turn("2026-11-30T23:30:00.000000Z", "fake/a", 3000, 500),
            turn("2026-12-01T08:00:00.000000Z", "fake/b", 100, 50),
            // outside the window
            turn("2026-10-01T08:00:00.000000Z", "fake/a", 9999, 9999),
        ];
        let r = aggregate(
            &turns,
            &prices,
            &tz,
            2,
            "2026-11-30".into(),
            "2026-12-01".into(),
        );
        assert_eq!(r.models[0].model, "fake/a");
        let a = &r.models[0].totals;
        assert_eq!((a.turns, a.input_tokens, a.output_tokens), (2, 4000, 1000));
        assert!((a.cost_usd.unwrap() - 0.018).abs() < 1e-12, "{a:?}");
        assert_eq!(r.models[1].totals.cost_usd, None);
        assert_eq!(r.unpriced, ["fake/b"]);
        assert_eq!(r.per_day.len(), 2);
        assert_eq!(r.per_day[0].date, "2026-11-30");
        assert_eq!(r.per_day[0].totals.input_tokens, 1000);
        assert_eq!(r.per_day[1].totals.input_tokens, 3100);
        assert_eq!(r.total.turns, 3);
        assert!((r.total.cost_usd.unwrap() - 0.018).abs() < 1e-12);
    }

    fn ev(seq: u64, ts: &str, kind: EventKind) -> ThreadEvent {
        ThreadEvent {
            seq,
            ts: ts.into(),
            kind,
        }
    }

    #[test]
    fn summaries_newest_first_with_status() {
        let a = ThreadSlice {
            thread_id: "A".into(),
            title: Some("Файлы".into()),
            events: vec![
                ev(
                    2,
                    "2026-12-01T10:00:00.000000Z",
                    EventKind::TurnStarted {
                        turn_id: "t1".into(),
                        model: "fake/a".into(),
                        user_seq: 1,
                    },
                ),
                ev(
                    3,
                    "2026-12-01T10:00:01.000000Z",
                    EventKind::ToolCall {
                        turn_id: "t1".into(),
                        call_id: "c".into(),
                        tool: "fs_write".into(),
                        args: serde_json::json!({}),
                    },
                ),
                ev(
                    9,
                    "2026-12-01T10:00:02.000000Z",
                    EventKind::TurnFinished {
                        turn_id: "t1".into(),
                        stop_reason: "end_turn".into(),
                        usage: TokenUsage {
                            input_tokens: Some(10),
                            output_tokens: Some(5),
                        },
                    },
                ),
            ],
        };
        let b = ThreadSlice {
            thread_id: "B".into(),
            title: None,
            events: vec![
                ev(
                    2,
                    "2026-12-01T11:00:00.000000Z",
                    EventKind::TurnStarted {
                        turn_id: "t2".into(),
                        model: "fake/b".into(),
                        user_seq: 1,
                    },
                ),
                ev(
                    3,
                    "2026-12-01T11:00:01.000000Z",
                    EventKind::TurnFailed {
                        turn_id: "t2".into(),
                        class: "auth".into(),
                        message: "no key".into(),
                    },
                ),
            ],
        };
        let s = summarize(&[a, b], &HashMap::new(), 10);
        assert_eq!(s[0].turn_id, "t2");
        assert_eq!(s[0].status, "failed");
        assert_eq!(s[0].error_class.as_deref(), Some("auth"));
        assert_eq!(s[1].status, "finished");
        assert_eq!(s[1].tool_calls, 1);
        assert_eq!(s[1].input_tokens, Some(10));
        assert_eq!(s[1].cost_usd, None);
        assert_eq!(summarize(&[], &HashMap::new(), 10), vec![]);
    }
}
