// Thread entries (stream.ts) → the view models the design-system components render
// (ToolCallLine, ApprovalCard). Pure; tests in view-models.test.ts.

import type { WireDecision } from '@/lib/api'
import { rememberCard } from '@/lib/memory'
import type { Approval, ApprovalStatus, Decision, ToolCall, ToolStatus } from '@/lib/types'
import { t } from '@/strings'
import { compactArgs, parseDiff, truncate } from './format'
import type { ApprovalEntry, ApprovalState, ToolEntry, ToolState } from './stream'

const TOOL_STATUS: Record<ToolState, ToolStatus> = {
  running: 'running',
  awaiting_approval: 'waiting',
  ok: 'done',
  error: 'error',
  cancelled: 'cancelled',
}

/** One collapsed line: the tool name, its status and duration; the result when expanded. */
export function toolCall(e: ToolEntry): ToolCall {
  const parts = [t.toolStatus[e.status] ?? e.status]
  if (typeof e.durationMs === 'number') parts.push(`${e.durationMs} мс`)
  return {
    id: e.callId,
    name: e.tool,
    label: t.toolDoing[e.tool] ?? e.tool,
    summary: parts.join(' · '),
    args: e.args === null || e.args === undefined ? undefined : compactArgs(e.args),
    detail: e.content ? truncate(e.content, 4000) : undefined,
    status: TOOL_STATUS[e.status],
  }
}

const APPROVAL_STATUS: Record<ApprovalState, ApprovalStatus> = {
  pending: 'pending',
  allow: 'allowed',
  deny: 'denied',
  allow_thread: 'allowed-thread',
  cancelled: 'cancelled',
}

/** The card: what will happen (diff, command, or the fact to remember) and the risk. */
export function approval(e: ApprovalEntry): Approval {
  const args = e.args === null || e.args === undefined ? undefined : JSON.stringify(e.args, null, 2)
  const base = {
    id: e.callId,
    skill: t.risk[e.risk] ?? e.risk,
    args,
    status: APPROVAL_STATUS[e.status],
  }
  if (e.tool === 'memory_remember') {
    const r = rememberCard(e.args)
    return { ...base, title: `${t.rememberTitle} (${r.kind})`, quote: r.text }
  }
  const diff = parseDiff(e.details) ?? undefined
  const path = (e.args as { path?: unknown } | null)?.path
  const doing = t.toolDoing[e.tool]
  return {
    ...base,
    title: doing && typeof path === 'string' ? `${doing} ${path}` : (doing ?? e.tool),
    diff,
    path: diff && typeof path === 'string' ? path : undefined,
    // without details the arguments are what the call will do (shown in both modes)
    details: diff ? undefined : (e.details ?? args),
  }
}

export const wireDecision = (d: Decision): WireDecision => (d === 'allow-thread' ? 'allow_thread' : d)
