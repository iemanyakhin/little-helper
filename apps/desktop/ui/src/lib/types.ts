// View models the chat components render. A6 maps lhd thread events onto them.

/** `waiting`: the call waits for an approval; `cancelled`: denied or the turn ended. */
export type ToolStatus = 'running' | 'done' | 'error' | 'waiting' | 'cancelled'

export interface ToolCall {
  id: string
  /** Tool name, e.g. `memory_search`. */
  name: string
  /** Human label, e.g. «Ищу в памяти». */
  label: string
  /** Short result, e.g. «2 источника». */
  summary?: string
  /** Arguments (JSON text), shown in Extended mode. */
  args?: string
  /** Human details shown when the line is expanded. */
  detail?: string
  status: ToolStatus
  ms?: number
}

export type DiffKind = 'add' | 'del' | 'ctx'

/** One change of an office edit: where, before, after (empty = none). */
export interface OfficeChange {
  where: string
  before: string
  after: string
}

/** What `office_edit` will change (spec: office-edit, «Approval card shows the diff»). */
export interface OfficeDiff {
  path: string
  /** All changes, also those not listed. */
  total: number
  changes: OfficeChange[]
  /** Before/after preview images (paths), when LibreOffice rendered them. */
  previews?: { before: string; after: string }
}

export interface DiffLine {
  kind: DiffKind
  text: string
}

export type Decision = 'allow' | 'deny' | 'allow-thread' | 'allow-project'
export type ApprovalStatus = 'pending' | 'allowed' | 'denied' | 'auto' | 'allowed-thread' | 'allowed-project' | 'cancelled'

export interface Approval {
  id: string
  /** Verb + object, e.g. «Изменить файл notes/plan.md». */
  title: string
  skill: string
  /** Where data goes: «на устройстве» / «облако». */
  dest?: string
  /** Whether the change can be undone; unknown (no line shown) when absent. */
  reversible?: boolean
  /** What the call will do in words or as a command (`approval_requested.details`). */
  details?: string
  /** A quoted text, e.g. the fact `memory_remember` will store. */
  quote?: string
  path?: string
  diff?: DiffLine[]
  /** Cell/paragraph changes of an office document edit (`office_edit`). */
  office?: OfficeDiff
  /** Raw tool arguments (JSON text), shown in Extended mode. */
  args?: string
  /** Why it asks although «Allow for this thread» was given (`approval_requested.reason`). */
  reason?: string
  /** The thread's project: «Разрешать в этом проекте» replaces «в этом разговоре». */
  project?: string
  /** The permission rule that asked, shown in Extended mode. */
  rule?: string
  status: ApprovalStatus
}

export type Privacy = 'local' | 'cloud'

export interface Command {
  id: string
  title: string
  group: string
  keywords: string[]
  shortcut?: string
}
