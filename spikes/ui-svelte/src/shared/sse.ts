// Shared (identical in both spikes): a mock of lhd's SSE endpoint and an SSE
// parser. The mock produces real `text/event-stream` bytes in a ReadableStream,
// so the client path (bytes -> parser -> events) is the same as with fetch().

import { replyScript, tokenize, type ScriptStep } from './scenario'
import type { ApprovalStatus, Decision, SseEvent } from './types'

export interface StreamOptions {
  /** Delay between tokens, ms (spike default 20). */
  tokenMs?: number
  signal?: AbortSignal
  /** Force (true) or suppress (false) the approval step; default by keyword. */
  approval?: boolean
}

const enc = new TextEncoder()

function frame(ev: SseEvent): Uint8Array {
  return enc.encode(`event: ${ev.event}\ndata: ${JSON.stringify(ev.data)}\n\n`)
}

function sleep(ms: number, signal?: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) return reject(new DOMException('aborted', 'AbortError'))
    const t = setTimeout(resolve, ms)
    signal?.addEventListener(
      'abort',
      () => {
        clearTimeout(t)
        reject(new DOMException('aborted', 'AbortError'))
      },
      { once: true },
    )
  })
}

/** In-page stand-in for `POST /v1/threads/:id/messages` + SSE + approvals. */
export class MockServer {
  private pending = new Map<string, (d: Decision) => void>()
  private threadAllowed = false
  private seq = 0

  /** Client answers an approval card (like `POST /v1/approvals/:id`). */
  decide(id: string, decision: Decision): void {
    const resolve = this.pending.get(id)
    if (!resolve) return
    this.pending.delete(id)
    resolve(decision)
  }

  reset(): void {
    this.threadAllowed = false
    this.pending.clear()
  }

  stream(userText: string, opts: StreamOptions = {}): ReadableStream<Uint8Array> {
    const tokenMs = opts.tokenMs ?? 20
    const signal = opts.signal
    const steps: ScriptStep[] = replyScript(userText, this.seq++, opts.approval)
    return new ReadableStream<Uint8Array>({
      start: async (ctrl) => {
        try {
          for (const step of steps) {
            if (step.kind === 'tool') {
              ctrl.enqueue(frame({ event: 'tool', data: { ...step.tool, status: 'running' } }))
              await sleep(step.tool.ms ?? 300, signal)
              ctrl.enqueue(frame({ event: 'tool', data: { ...step.tool, status: 'done' } }))
            } else if (step.kind === 'token') {
              ctrl.enqueue(frame({ event: 'token', data: { t: step.t } }))
              await sleep(tokenMs, signal)
            } else {
              const a = step.approval
              if (this.threadAllowed) {
                ctrl.enqueue(frame({ event: 'approval', data: { ...a, status: 'auto' } }))
                continue
              }
              ctrl.enqueue(frame({ event: 'approval', data: { ...a, status: 'pending' } }))
              const decision = await new Promise<Decision>((resolve, reject) => {
                this.pending.set(a.id, resolve)
                signal?.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')), {
                  once: true,
                })
              })
              if (decision === 'allow-thread') this.threadAllowed = true
              const status: ApprovalStatus = decision === 'deny' ? 'denied' : 'allowed'
              ctrl.enqueue(frame({ event: 'approval_result', data: { id: a.id, status } }))
              if (decision === 'deny') {
                for (const t of tokenize(' Хорошо, файл не трогаю.')) {
                  ctrl.enqueue(frame({ event: 'token', data: { t } }))
                  await sleep(tokenMs, signal)
                }
                break
              }
            }
          }
          ctrl.enqueue(frame({ event: 'done', data: {} }))
          ctrl.close()
        } catch (e) {
          if ((e as Error).name === 'AbortError') ctrl.close()
          else ctrl.error(e)
        }
      },
    })
  }
}

/** Parses `text/event-stream` bytes into typed events. */
export async function* readSse(stream: ReadableStream<Uint8Array>): AsyncGenerator<SseEvent> {
  const reader = stream.getReader()
  const decoder = new TextDecoder()
  let buf = ''
  for (;;) {
    const { value, done } = await reader.read()
    if (done) break
    buf += decoder.decode(value, { stream: true })
    let idx: number
    while ((idx = buf.indexOf('\n\n')) >= 0) {
      const block = buf.slice(0, idx)
      buf = buf.slice(idx + 2)
      let event = 'message'
      const data: string[] = []
      for (const line of block.split('\n')) {
        if (line.startsWith('event:')) event = line.slice(6).trim()
        else if (line.startsWith('data:')) data.push(line.slice(5).replace(/^ /, ''))
      }
      yield { event, data: JSON.parse(data.join('\n')) } as SseEvent
    }
  }
}
