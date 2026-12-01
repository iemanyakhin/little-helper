import { seedHistory } from '../shared/scenario'
import { MockServer, readSse } from '../shared/sse'
import type { Approval, Decision, Message, SseEvent } from '../shared/types'

/** Applies one SSE event to the streaming (assistant) message, in place. */
export function applyEvent(msg: Message, ev: SseEvent): void {
  const parts = msg.parts
  switch (ev.event) {
    case 'token': {
      const last = parts[parts.length - 1]
      if (last?.kind === 'text') last.text += ev.data.t
      else parts.push({ kind: 'text', text: ev.data.t.trimStart() })
      break
    }
    case 'tool': {
      const part = parts.find((p) => p.kind === 'tool' && p.tool.id === ev.data.id)
      if (part?.kind === 'tool') part.tool = ev.data
      else parts.push({ kind: 'tool', tool: ev.data })
      break
    }
    case 'approval':
      parts.push({ kind: 'approval', approval: ev.data })
      break
    case 'approval_result':
      for (const p of parts) if (p.kind === 'approval' && p.approval.id === ev.data.id) p.approval.status = ev.data.status
      break
    case 'done':
      msg.streaming = false
      break
  }
}

let nextId = 0

export class Chat {
  messages = $state<Message[]>([])
  streaming = $state(false)
  tokenMs: number | undefined
  #server = new MockServer()
  #abort: AbortController | null = null

  constructor(tokenMs?: number) {
    this.tokenMs = tokenMs
  }

  get pendingApproval(): Approval | undefined {
    const last = this.messages[this.messages.length - 1]
    const part = last?.parts.find((p) => p.kind === 'approval' && p.approval.status === 'pending')
    return part?.kind === 'approval' ? part.approval : undefined
  }

  send = async (text: string) => {
    if (!text.trim() || this.#abort) return
    const ac = new AbortController()
    this.#abort = ac
    this.streaming = true
    this.messages.push(
      { id: `m${nextId++}`, role: 'user', parts: [{ kind: 'text', text }] },
      { id: `m${nextId++}`, role: 'assistant', parts: [], streaming: true },
    )
    const msg = this.messages[this.messages.length - 1]
    try {
      const stream = this.#server.stream(text, { tokenMs: this.tokenMs, signal: ac.signal })
      for await (const ev of readSse(stream)) applyEvent(msg, ev)
    } catch (e) {
      msg.error = (e as Error).message
    } finally {
      msg.streaming = false
      this.#abort = null
      this.streaming = false
    }
  }

  stop = () => this.#abort?.abort()
  decide = (id: string, d: Decision) => this.#server.decide(id, d)
  seed = (n: number) => {
    this.messages = seedHistory(n)
  }
  clear = () => {
    this.#abort?.abort()
    this.#server.reset()
    this.messages = []
  }
  isStreaming = () => this.streaming
}
