// View models the chat components render. A6 maps lhd thread events onto them.

export type ToolStatus = 'running' | 'done' | 'error'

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

export interface DiffLine {
  kind: DiffKind
  text: string
}

export type Decision = 'allow' | 'deny' | 'allow-thread'
export type ApprovalStatus = 'pending' | 'allowed' | 'denied' | 'auto'

export interface Approval {
  id: string
  /** Verb + object, e.g. «Изменить файл notes/plan.md». */
  title: string
  skill: string
  /** Where data goes: «на устройстве» / «облако». */
  dest: string
  reversible: boolean
  path?: string
  diff?: DiffLine[]
  /** Raw tool arguments (JSON text), shown in Extended mode. */
  args?: string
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
