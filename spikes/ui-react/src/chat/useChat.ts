import { useCallback, useMemo, useReducer, useRef } from 'react'
import { seedHistory } from '@/shared/scenario'
import { MockServer, readSse } from '@/shared/sse'
import type { Decision, Message, Part, SseEvent } from '@/shared/types'

interface State {
  messages: Message[]
  streaming: boolean
}

type Action =
  | { type: 'send'; user: Message; assistant: Message }
  | { type: 'event'; ev: SseEvent }
  | { type: 'end'; error?: string }
  | { type: 'set'; messages: Message[] }

/** Applies one SSE event to the streaming (assistant) message. Immutable. */
export function applyEvent(msg: Message, ev: SseEvent): Message {
  const parts = msg.parts
  switch (ev.event) {
    case 'token': {
      const last = parts[parts.length - 1]
      if (last?.kind === 'text') {
        return { ...msg, parts: [...parts.slice(0, -1), { kind: 'text', text: last.text + ev.data.t }] }
      }
      return { ...msg, parts: [...parts, { kind: 'text', text: ev.data.t.trimStart() }] }
    }
    case 'tool': {
      const i = parts.findIndex((p) => p.kind === 'tool' && p.tool.id === ev.data.id)
      const part: Part = { kind: 'tool', tool: ev.data }
      if (i < 0) return { ...msg, parts: [...parts, part] }
      return { ...msg, parts: parts.map((p, j) => (j === i ? part : p)) }
    }
    case 'approval':
      return { ...msg, parts: [...parts, { kind: 'approval', approval: ev.data }] }
    case 'approval_result':
      return {
        ...msg,
        parts: parts.map((p) =>
          p.kind === 'approval' && p.approval.id === ev.data.id
            ? { kind: 'approval', approval: { ...p.approval, status: ev.data.status } }
            : p,
        ),
      }
    case 'done':
      return { ...msg, streaming: false }
  }
}

function updateLast(messages: Message[], fn: (m: Message) => Message): Message[] {
  const last = messages[messages.length - 1]
  if (!last || last.role !== 'assistant') return messages
  const next = messages.slice()
  next[next.length - 1] = fn(last)
  return next
}

function reducer(state: State, action: Action): State {
  switch (action.type) {
    case 'send':
      return { messages: [...state.messages, action.user, action.assistant], streaming: true }
    case 'event':
      return { ...state, messages: updateLast(state.messages, (m) => applyEvent(m, action.ev)) }
    case 'end':
      return {
        streaming: false,
        messages: updateLast(state.messages, (m) => ({ ...m, streaming: false, error: action.error })),
      }
    case 'set':
      return { messages: action.messages, streaming: false }
  }
}

let nextId = 0

export interface ChatOptions {
  tokenMs?: number
}

export function useChat(opts: ChatOptions = {}) {
  const [state, dispatch] = useReducer(reducer, { messages: [], streaming: false })
  const server = useRef(new MockServer())
  const abort = useRef<AbortController | null>(null)
  const streamingRef = useRef(false)
  streamingRef.current = state.streaming

  const send = useCallback(
    async (text: string) => {
      if (!text.trim() || abort.current) return
      const ac = new AbortController()
      abort.current = ac
      streamingRef.current = true
      dispatch({
        type: 'send',
        user: { id: `m${nextId++}`, role: 'user', parts: [{ kind: 'text', text }] },
        assistant: { id: `m${nextId++}`, role: 'assistant', parts: [], streaming: true },
      })
      let error: string | undefined
      try {
        const stream = server.current.stream(text, { tokenMs: opts.tokenMs, signal: ac.signal })
        for await (const ev of readSse(stream)) dispatch({ type: 'event', ev })
      } catch (e) {
        error = (e as Error).message
      } finally {
        abort.current = null
        streamingRef.current = false
        dispatch({ type: 'end', error })
      }
    },
    [opts.tokenMs],
  )

  const stop = useCallback(() => abort.current?.abort(), [])
  const decide = useCallback((id: string, d: Decision) => server.current.decide(id, d), [])
  const seed = useCallback((n: number) => dispatch({ type: 'set', messages: seedHistory(n) }), [])
  const clear = useCallback(() => {
    abort.current?.abort()
    server.current.reset()
    dispatch({ type: 'set', messages: [] })
  }, [])

  // Stable identity: consumers put it in effect deps.
  const isStreaming = useCallback(() => streamingRef.current, [])

  const pendingApproval = useMemo(() => {
    const last = state.messages[state.messages.length - 1]
    const part = last?.parts.find((p) => p.kind === 'approval' && p.approval.status === 'pending')
    return part?.kind === 'approval' ? part.approval : undefined
  }, [state.messages])

  return {
    messages: state.messages,
    streaming: state.streaming,
    pendingApproval,
    send,
    stop,
    decide,
    seed,
    clear,
    isStreaming,
  }
}
