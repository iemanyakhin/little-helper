// Thread entries (stream.ts) → the view models the design-system components render
// (ToolCallLine, ApprovalCard). Pure; tests in view-models.test.ts.

import type { WireDecision } from '@/lib/api'
import { rememberCard } from '@/lib/memory'
import type { Approval, ApprovalStatus, Decision, ToolCall, ToolStatus } from '@/lib/types'
import { t } from '@/strings'
import { compactArgs, parseDiff, parseOfficeDiff, truncate } from './format'
import type { ApprovalEntry, ApprovalState, ToolEntry, ToolState } from './stream'
import { toolName } from '@/lib/tools'

const TOOL_STATUS: Record<ToolState, ToolStatus> = {
  running: 'running',
  awaiting_approval: 'waiting',
  ok: 'done',
  error: 'error',
  cancelled: 'cancelled',
}

/** Shell tools whose command is shown in the line and the card title. */
const SHELL_TOOLS = new Set(['shell_run', 'shell_read'])

/** Characters of a command shown in a collapsed line or a card title. */
export const COMMAND_CHARS = 80

/** `{command, workdir}` of a shell tool call, null for other tools. */
export function shellCommand(tool: string, args: unknown): { command: string; workdir: string | null } | null {
  if (!SHELL_TOOLS.has(tool)) return null
  const a = args as { command?: unknown; workdir?: unknown } | null
  if (typeof a?.command !== 'string') return null
  return { command: a.command, workdir: typeof a.workdir === 'string' && a.workdir ? a.workdir : null }
}

/** The command on one line, cut to [`COMMAND_CHARS`]. */
const oneLine = (cmd: string) => truncate(cmd.replace(/\s*\n\s*/g, ' ').trim(), COMMAND_CHARS)

/** One collapsed line: the tool name, its status and duration; the result when expanded.
 * Shell tools show their command in the line, and the whole command and folder expanded. */
export function toolCall(e: ToolEntry): ToolCall {
  const parts = [t.toolStatus[e.status] ?? e.status]
  if (typeof e.durationMs === 'number') parts.push(`${e.durationMs} мс`)
  const doing = toolName(e.tool)
  const sh = shellCommand(e.tool, e.args)
  const result = e.content ? truncate(e.content, 4000) : undefined
  const head = sh ? `$ ${sh.command}\n${t.shellWorkdir}: ${sh.workdir ?? t.shellDefaultWorkdir}` : undefined
  return {
    id: e.callId,
    name: e.tool,
    label: sh ? `${doing}: ${oneLine(sh.command)}` : doing,
    summary: parts.join(' · '),
    args: e.args === null || e.args === undefined ? undefined : compactArgs(e.args),
    detail: head ? (result ? `${head}\n\n${result}` : head) : result,
    status: TOOL_STATUS[e.status],
  }
}

const APPROVAL_STATUS: Record<ApprovalState, ApprovalStatus> = {
  pending: 'pending',
  allow: 'allowed',
  deny: 'denied',
  allow_thread: 'allowed-thread',
  allow_project: 'allowed-project',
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
    project: e.project ?? undefined,
  }
  if (e.tool === 'memory_remember') {
    const r = rememberCard(e.args)
    return { ...base, title: `${t.rememberTitle} (${r.kind})`, quote: r.text }
  }
  const office = e.tool === 'office_edit' ? parseOfficeDiff(e.details) : null
  if (office) {
    const name = office.path.split('/').pop() ?? office.path
    return { ...base, reason: e.reason ?? undefined, title: `${toolName('office_edit')} ${name}`, office, path: office.path, reversible: true }
  }
  const diff = parseDiff(e.details) ?? undefined
  const path = (e.args as { path?: unknown } | null)?.path
  const doing = toolName(e.tool)
  const sh = shellCommand(e.tool, e.args)
  const reason = e.reason ?? undefined
  if (sh) {
    // the daemon's details hold the full command, working folder and network setting
    const fallback = `$ ${sh.command}\n${t.shellWorkdir}: ${sh.workdir ?? t.shellDefaultWorkdir}`
    return { ...base, title: `${doing}: ${oneLine(sh.command)}`, details: e.details ?? fallback, reason }
  }
  return {
    ...base,
    reason,
    title: typeof path === 'string' && doing !== e.tool ? `${doing} ${path}` : doing,
    diff,
    path: diff && typeof path === 'string' ? path : undefined,
    // without details the arguments are what the call will do (shown in both modes)
    details: diff ? undefined : (e.details ?? args),
  }
}

export const wireDecision = (d: Decision): WireDecision =>
  d === 'allow-thread' ? 'allow_thread' : d === 'allow-project' ? 'allow_project' : d
