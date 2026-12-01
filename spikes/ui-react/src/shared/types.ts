// Shared (identical in ui-react and ui-svelte): wire events of the mock SSE
// stream and the chat model both UIs render.

export type ToolStatus = 'running' | 'done' | 'error'

export interface ToolCall {
  id: string
  name: string
  /** Human label, e.g. «Ищу в памяти». */
  label: string
  /** Short result, e.g. «2 источника». */
  summary?: string
  /** Arguments / details shown when the line is expanded. */
  detail: string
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
  path: string
  diff: DiffLine[]
  status: ApprovalStatus
}

export type Part =
  | { kind: 'text'; text: string }
  | { kind: 'tool'; tool: ToolCall }
  | { kind: 'approval'; approval: Approval }

export interface Message {
  id: string
  role: 'user' | 'assistant'
  parts: Part[]
  streaming?: boolean
  error?: string
}

export type SseEvent =
  | { event: 'tool'; data: ToolCall }
  | { event: 'token'; data: { t: string } }
  | { event: 'approval'; data: Approval }
  | { event: 'approval_result'; data: { id: string; status: ApprovalStatus } }
  | { event: 'done'; data: Record<string, never> }

export interface Command {
  id: string
  title: string
  group: string
  keywords: string[]
  shortcut?: string
}
