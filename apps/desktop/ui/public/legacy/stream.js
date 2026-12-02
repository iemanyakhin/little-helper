// Thread view state built from stream items (pure; unit-tested with `node --test`).
//
// Items come from the Rust `follow` command: {event: ThreadEvent} | {delta: {turn_id, text}} |
// {reconnecting: {error}}. Committed events are applied once each, in seq order: an event with
// a seq not above the last applied one is ignored, so a resumed stream never duplicates.

/** A fresh view of one thread. */
export function initial(threadId = null) {
  return {
    threadId,
    lastSeq: 0,
    /** Entries in display order (see `apply`). */
    entries: [],
    /** Turn currently running (null when idle). */
    turn: null,
    /** Model of the running/last turn. */
    model: null,
    /** "ok" | "reconnecting" */
    connection: "ok",
    connectionError: null,
    /** Memory facts used per turn (`memory_context`): turn id → fact ids, first use first. */
    memory: {},
  };
}

function findLast(entries, pred) {
  for (let i = entries.length - 1; i >= 0; i--) {
    if (pred(entries[i])) return entries[i];
  }
  return null;
}

function draft(state, turnId) {
  const last = state.entries[state.entries.length - 1];
  if (last && last.kind === "assistant" && last.turnId === turnId && last.streaming) return last;
  return null;
}

function endTurn(state, turnId) {
  for (const e of state.entries) {
    if (e.turnId !== turnId) continue;
    if (e.kind === "assistant" && e.streaming) {
      e.streaming = false;
      e.partial = true;
    }
    if (e.kind === "tool" && (e.status === "running" || e.status === "awaiting_approval")) {
      e.status = "cancelled";
    }
    if (e.kind === "approval" && e.status === "pending") e.status = "cancelled";
  }
  if (state.turn === turnId) state.turn = null;
}

/** Apply one committed event (journal or stream). Returns the state (mutated). */
export function applyEvent(state, ev) {
  if (typeof ev.seq !== "number" || ev.seq <= state.lastSeq) return state;
  state.lastSeq = ev.seq;
  state.connection = "ok";
  state.connectionError = null;
  const t = ev.turn_id;
  switch (ev.type) {
    case "user_message":
      state.entries.push({ kind: "user", seq: ev.seq, text: ev.text });
      break;
    case "turn_started":
      state.turn = t;
      state.model = ev.model;
      break;
    case "steer_applied":
      break;
    case "memory_context": {
      const ids = (state.memory[t] ??= []);
      for (const id of ev.fact_ids ?? []) if (!ids.includes(id)) ids.push(id);
      break;
    }
    case "assistant_message": {
      const d = draft(state, t);
      if (d) {
        d.text = ev.text;
        d.streaming = false;
        d.partial = !!ev.partial;
        d.seq = ev.seq;
      } else {
        state.entries.push({
          kind: "assistant",
          turnId: t,
          seq: ev.seq,
          text: ev.text,
          partial: !!ev.partial,
          streaming: false,
          stopped: false,
        });
      }
      break;
    }
    case "tool_call":
      state.entries.push({
        kind: "tool",
        turnId: t,
        callId: ev.call_id,
        tool: ev.tool,
        args: ev.args,
        status: "running",
        content: null,
        durationMs: null,
      });
      break;
    case "tool_result": {
      const e = findLast(state.entries, (x) => x.kind === "tool" && x.callId === ev.call_id);
      const status = ev.is_error ? "error" : "ok";
      if (e) {
        e.status = status;
        e.content = ev.content;
        e.durationMs = ev.duration_ms ?? null;
      } else {
        state.entries.push({
          kind: "tool",
          turnId: t,
          callId: ev.call_id,
          tool: ev.tool,
          args: null,
          status,
          content: ev.content,
          durationMs: ev.duration_ms ?? null,
        });
      }
      break;
    }
    case "approval_requested": {
      // The journal order is tool_call → approval_requested → tool_result: the card goes first
      // and the call's tool line moves below it, so nothing looks done before it was allowed.
      const i = state.entries.findLastIndex(
        (x) => x.kind === "tool" && x.callId === ev.call_id && x.turnId === t,
      );
      const tool = i >= 0 ? state.entries.splice(i, 1)[0] : null;
      if (tool && tool.status === "running") tool.status = "awaiting_approval";
      state.entries.push({
        kind: "approval",
        turnId: t,
        callId: ev.call_id,
        tool: ev.tool,
        risk: ev.risk,
        args: ev.args,
        details: ev.details ?? null,
        status: "pending",
      });
      if (tool) state.entries.push(tool);
      break;
    }
    case "approval_resolved": {
      const e = findLast(state.entries, (x) => x.kind === "approval" && x.callId === ev.call_id);
      if (e) e.status = ev.decision;
      const tool = findLast(state.entries, (x) => x.kind === "tool" && x.callId === ev.call_id);
      if (tool && tool.status === "awaiting_approval") {
        tool.status = ev.decision === "deny" ? "cancelled" : "running";
      }
      break;
    }
    case "turn_finished":
      endTurn(state, t);
      break;
    case "turn_failed":
      endTurn(state, t);
      state.entries.push({ kind: "error", turnId: t, errorClass: ev.class, message: ev.message });
      break;
    case "turn_stopped":
      for (const e of state.entries) {
        if (e.kind === "assistant" && e.turnId === t) e.stopped = true;
      }
      endTurn(state, t);
      state.entries.push({ kind: "stopped", turnId: t });
      break;
    default:
      break;
  }
  return state;
}

/** Apply one stream item. */
export function apply(state, item) {
  if (item.event) return applyEvent(state, item.event);
  if (item.delta) {
    const { turn_id: t, text } = item.delta;
    if (state.turn !== t) return state; // a delta of a turn we have not seen start
    const d = draft(state, t);
    if (d) d.text += text;
    else
      state.entries.push({
        kind: "assistant",
        turnId: t,
        seq: null,
        text,
        partial: false,
        streaming: true,
        stopped: false,
      });
    return state;
  }
  if (item.reconnecting) {
    state.connection = "reconnecting";
    state.connectionError = item.reconnecting.error;
  }
  return state;
}

/** Build a view from a whole journal. */
export function fromEvents(threadId, events) {
  const s = initial(threadId);
  for (const e of events) applyEvent(s, e);
  return s;
}

/**
 * Ids of the memory facts used by the turn of `entry` when it is that turn's last answer
 * (the "Использованы факты (N)" line goes under it); otherwise an empty list.
 */
export function usedFacts(state, entry) {
  if (entry?.kind !== "assistant") return [];
  const ids = state.memory[entry.turnId];
  if (!ids?.length) return [];
  const last = findLast(state.entries, (e) => e.kind === "assistant" && e.turnId === entry.turnId);
  return last === entry ? ids : [];
}

/** Whether a turn is running (Stop is offered). */
export function running(state) {
  return state.turn !== null;
}

/** Approvals still waiting for the user. */
export function pendingApprovals(state) {
  return state.entries.filter((e) => e.kind === "approval" && e.status === "pending");
}

/** The answer text of the latest assistant entries after the last user message (quick ask). */
export function lastAnswer(state) {
  const parts = [];
  for (let i = state.entries.length - 1; i >= 0; i--) {
    const e = state.entries[i];
    if (e.kind === "user") break;
    if (e.kind === "assistant") parts.unshift(e.text);
  }
  return parts.join("\n\n");
}
