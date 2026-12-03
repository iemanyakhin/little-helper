// Thread view state built from stream items: a TypeScript port of the legacy
// `public/legacy/stream.js` with the same rules (pure; tests in stream.test.ts).
//
// Items come from the Rust `follow` command: {event} | {delta: {turn_id, text}} |
// {reconnecting: {error}}. Committed events are applied once each, in seq order: an event
// with a seq not above the last applied one is ignored, so a resumed stream never duplicates.
// Every entry gets a `key` that never changes (React list keys survive the reordering of a
// tool line below its approval card and a draft becoming the committed answer).

import type { StreamItem, ThreadEvent } from '@/lib/api'

export type ToolState = 'running' | 'awaiting_approval' | 'ok' | 'error' | 'cancelled'
export type ApprovalState = 'pending' | 'allow' | 'deny' | 'allow_thread' | 'allow_project' | 'cancelled'

export type Entry =
  | { kind: 'user'; key: number; seq: number; text: string }
  | {
      kind: 'assistant'
      key: number
      turnId: string
      seq: number | null
      text: string
      partial: boolean
      streaming: boolean
      stopped: boolean
    }
  | {
      kind: 'tool'
      key: number
      turnId: string
      callId: string
      tool: string
      args: unknown
      status: ToolState
      content: string | null
      durationMs: number | null
    }
  | {
      kind: 'approval'
      key: number
      turnId: string
      callId: string
      tool: string
      risk: string
      args: unknown
      details: string | null
      /** Why the user is asked although `allow_thread` or the risk would not ask (localized). */
      reason: string | null
      /** Calls of one model step asked together (`approval_requested.batch`). */
      batch: { id: string; size: number } | null
      /** The thread's project when «Разрешать в этом проекте» is offered. */
      project: string | null
      status: ApprovalState
    }
  | {
      /** A call that changed data without a card, or after one (`action_done`). */
      kind: 'done'
      key: number
      turnId: string
      seq: number
      callId: string
      tool: string
      summary: string
      /** Present while the action can be undone (`POST /v1/undo/{id}`). */
      undoId: string | null
      expiresAt: string | null
      undone: boolean
    }
  | { kind: 'error'; key: number; turnId: string; errorClass: string; message: string }
  | { kind: 'stopped'; key: number; turnId: string }

export type AssistantEntry = Extract<Entry, { kind: 'assistant' }>
export type ToolEntry = Extract<Entry, { kind: 'tool' }>
export type ApprovalEntry = Extract<Entry, { kind: 'approval' }>
export type DoneEntry = Extract<Entry, { kind: 'done' }>

export interface ThreadView {
  threadId: string | null
  lastSeq: number
  entries: Entry[]
  /** Turn currently running (null when idle). */
  turn: string | null
  /** Model of the running/last turn. */
  model: string | null
  connection: 'ok' | 'reconnecting'
  connectionError: string | null
  /** Memory facts used per turn (`memory_context`): turn id → fact ids, first use first. */
  memory: Record<string, string[]>
  /** What the journal says about each turn (model, times, token usage) for the meta line. */
  turns: Record<string, TurnInfo>
  nextKey: number
}

export interface TurnInfo {
  model: string | null
  startedAt: string | null
  finishedAt: string | null
  inputTokens: number | null
  outputTokens: number | null
}

type NewEntry = Entry extends infer E ? (E extends Entry ? Omit<E, 'key'> : never) : never

export function initial(threadId: string | null = null): ThreadView {
  return {
    threadId,
    lastSeq: 0,
    entries: [],
    turn: null,
    model: null,
    connection: 'ok',
    connectionError: null,
    memory: {},
    turns: {},
    nextKey: 1,
  }
}

function make(state: ThreadView, e: NewEntry): Entry {
  return { ...e, key: state.nextKey++ } as Entry
}

function findLast<T extends Entry>(entries: Entry[], pred: (e: Entry) => e is T): T | null {
  for (let i = entries.length - 1; i >= 0; i--) {
    const e = entries[i]
    if (pred(e)) return e
  }
  return null
}

function draft(state: ThreadView, turnId: string): AssistantEntry | null {
  const last = state.entries.at(-1)
  return last && last.kind === 'assistant' && last.turnId === turnId && last.streaming ? last : null
}

function endTurn(state: ThreadView, turnId: string) {
  for (const e of state.entries) {
    if (!('turnId' in e) || e.turnId !== turnId) continue
    if (e.kind === 'assistant' && e.streaming) {
      e.streaming = false
      e.partial = true
    }
    if (e.kind === 'tool' && (e.status === 'running' || e.status === 'awaiting_approval')) e.status = 'cancelled'
    if (e.kind === 'approval' && e.status === 'pending') e.status = 'cancelled'
  }
  if (state.turn === turnId) state.turn = null
}

const batchOf = (v: unknown): { id: string; size: number } | null => {
  const b = v as { id?: unknown; size?: unknown } | null | undefined
  return b && typeof b.id === 'string' && typeof b.size === 'number' && b.size > 1 ? { id: b.id, size: b.size } : null
}

const str = (v: unknown) => (typeof v === 'string' ? v : String(v ?? ''))

/** Apply one committed event (journal or stream). Returns the state (mutated). */
export function applyEvent(state: ThreadView, ev: ThreadEvent): ThreadView {
  if (typeof ev.seq !== 'number' || ev.seq <= state.lastSeq) return state
  state.lastSeq = ev.seq
  state.connection = 'ok'
  state.connectionError = null
  const t = str(ev.turn_id)
  const isTool = (callId: unknown) => (x: Entry): x is ToolEntry => x.kind === 'tool' && x.callId === callId
  switch (ev.type) {
    case 'user_message':
      state.entries.push(make(state, { kind: 'user', seq: ev.seq, text: str(ev.text) }))
      break
    case 'turn_started':
      state.turn = t
      state.model = (ev.model as string) ?? null
      state.turns[t] = { model: state.model, startedAt: ev.ts ?? null, finishedAt: null, inputTokens: null, outputTokens: null }
      break
    case 'memory_context': {
      const ids = (state.memory[t] ??= [])
      for (const id of (ev.fact_ids as string[] | undefined) ?? []) if (!ids.includes(id)) ids.push(id)
      break
    }
    case 'assistant_message': {
      const d = draft(state, t)
      if (d) {
        d.text = str(ev.text)
        d.streaming = false
        d.partial = !!ev.partial
        d.seq = ev.seq
      } else {
        state.entries.push(
          make(state, {
            kind: 'assistant',
            turnId: t,
            seq: ev.seq,
            text: str(ev.text),
            partial: !!ev.partial,
            streaming: false,
            stopped: false,
          }),
        )
      }
      break
    }
    case 'tool_call':
      state.entries.push(
        make(state, {
          kind: 'tool',
          turnId: t,
          callId: str(ev.call_id),
          tool: str(ev.tool),
          args: ev.args,
          status: 'running',
          content: null,
          durationMs: null,
        }),
      )
      break
    case 'tool_result': {
      const e = findLast(state.entries, isTool(ev.call_id))
      const status = ev.is_error ? 'error' : 'ok'
      const durationMs = typeof ev.duration_ms === 'number' ? ev.duration_ms : null
      if (e) {
        e.status = status
        e.content = str(ev.content)
        e.durationMs = durationMs
      } else {
        state.entries.push(
          make(state, {
            kind: 'tool',
            turnId: t,
            callId: str(ev.call_id),
            tool: str(ev.tool),
            args: null,
            status,
            content: str(ev.content),
            durationMs,
          }),
        )
      }
      break
    }
    case 'approval_requested': {
      // The journal order is tool_call → approval_requested → tool_result: the card goes first
      // and the call's tool line moves below it, so nothing looks done before it was allowed.
      const i = state.entries.findLastIndex((x) => x.kind === 'tool' && x.callId === ev.call_id && x.turnId === t)
      const tool = i >= 0 ? (state.entries.splice(i, 1)[0] as ToolEntry) : null
      if (tool && tool.status === 'running') tool.status = 'awaiting_approval'
      state.entries.push(
        make(state, {
          kind: 'approval',
          turnId: t,
          callId: str(ev.call_id),
          tool: str(ev.tool),
          risk: str(ev.risk),
          args: ev.args,
          details: typeof ev.details === 'string' ? ev.details : null,
          reason: typeof ev.reason === 'string' ? ev.reason : null,
          batch: batchOf(ev.batch),
          project: typeof ev.project === 'string' && ev.project ? ev.project : null,
          status: 'pending',
        }),
      )
      if (tool) state.entries.push(tool)
      break
    }
    case 'approval_resolved': {
      const e = findLast(state.entries, (x): x is ApprovalEntry => x.kind === 'approval' && x.callId === ev.call_id)
      if (e) e.status = ev.decision as ApprovalState
      const tool = findLast(state.entries, isTool(ev.call_id))
      if (tool && tool.status === 'awaiting_approval') tool.status = ev.decision === 'deny' ? 'cancelled' : 'running'
      break
    }
    case 'action_done':
      state.entries.push(
        make(state, {
          kind: 'done',
          turnId: t,
          seq: ev.seq,
          callId: str(ev.call_id),
          tool: str(ev.tool),
          summary: str(ev.summary),
          undoId: typeof ev.undo_id === 'string' ? ev.undo_id : null,
          expiresAt: typeof ev.expires_at === 'string' ? ev.expires_at : null,
          undone: false,
        }),
      )
      break
    case 'action_undone': {
      const e = findLast(state.entries, (x): x is DoneEntry => x.kind === 'done' && x.undoId === ev.undo_id)
      if (e) e.undone = true
      break
    }
    case 'turn_finished': {
      endTurn(state, t)
      const info = state.turns[t]
      const usage = ev.usage as { input_tokens?: unknown; output_tokens?: unknown } | undefined
      if (info) {
        info.finishedAt = ev.ts ?? null
        info.inputTokens = typeof usage?.input_tokens === 'number' ? usage.input_tokens : null
        info.outputTokens = typeof usage?.output_tokens === 'number' ? usage.output_tokens : null
      }
      break
    }
    case 'turn_failed':
      endTurn(state, t)
      state.entries.push(make(state, { kind: 'error', turnId: t, errorClass: str(ev.class), message: str(ev.message) }))
      break
    case 'turn_stopped':
      for (const e of state.entries) if (e.kind === 'assistant' && e.turnId === t) e.stopped = true
      endTurn(state, t)
      state.entries.push(make(state, { kind: 'stopped', turnId: t }))
      break
    default:
      break
  }
  return state
}

/** Apply one stream item. */
export function apply(state: ThreadView, item: StreamItem): ThreadView {
  if (item.event) return applyEvent(state, item.event)
  if (item.delta) {
    const { turn_id: t, text } = item.delta
    if (state.turn !== t) return state // a delta of a turn we have not seen start
    const d = draft(state, t)
    if (d) d.text += text
    else
      state.entries.push(
        make(state, { kind: 'assistant', turnId: t, seq: null, text, partial: false, streaming: true, stopped: false }),
      )
    return state
  }
  if (item.reconnecting) {
    state.connection = 'reconnecting'
    state.connectionError = item.reconnecting.error
  }
  return state
}

/** Build a view from a whole journal. */
export function fromEvents(threadId: string, events: ThreadEvent[]): ThreadView {
  const s = initial(threadId)
  for (const e of events) applyEvent(s, e)
  return s
}

/**
 * Ids of the memory facts used by the turn of `entry` when it is that turn's last answer
 * (the «Использованы факты (N)» line goes under it); otherwise an empty list.
 */
export function usedFacts(state: ThreadView, entry: Entry | undefined): string[] {
  if (entry?.kind !== 'assistant') return []
  const ids = state.memory[entry.turnId]
  if (!ids?.length) return []
  const last = findLast(state.entries, (e): e is AssistantEntry => e.kind === 'assistant' && e.turnId === entry.turnId)
  return last === entry ? ids : []
}

/** The meta line of an answer: present under the last answer of a finished turn. */
export function turnMeta(state: ThreadView, entry: Entry | undefined): (TurnInfo & { ms: number | null }) | null {
  if (entry?.kind !== 'assistant' || entry.streaming) return null
  const info = state.turns[entry.turnId]
  if (!info || !info.finishedAt) return null
  const last = findLast(state.entries, (e): e is AssistantEntry => e.kind === 'assistant' && e.turnId === entry.turnId)
  if (last !== entry) return null
  const ms = info.startedAt ? Date.parse(info.finishedAt) - Date.parse(info.startedAt) : NaN
  return { ...info, ms: Number.isFinite(ms) && ms >= 0 ? ms : null }
}

/** Whether a turn is running (Stop is offered). */
export const running = (state: ThreadView) => state.turn !== null

/** Approvals still waiting for the user. */
export const pendingApprovals = (state: ThreadView) =>
  state.entries.filter((e): e is ApprovalEntry => e.kind === 'approval' && e.status === 'pending')

/** The answer text of the latest assistant entries after the last user message (quick ask). */
export function lastAnswer(state: ThreadView): string {
  const parts: string[] = []
  for (let i = state.entries.length - 1; i >= 0; i--) {
    const e = state.entries[i]
    if (e.kind === 'user') break
    if (e.kind === 'assistant') parts.unshift(e.text)
  }
  return parts.join('\n\n')
}

/** Whether a done action can still be undone at `now` (ms). */
export const undoable = (e: DoneEntry, now = Date.now()) =>
  Boolean(e.undoId) && !e.undone && (!e.expiresAt || Date.parse(e.expiresAt) > now)
