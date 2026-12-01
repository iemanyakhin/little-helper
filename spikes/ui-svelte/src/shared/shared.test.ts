// Shared (identical in both spikes): unit tests for the framework-free code.
import { describe, expect, it } from 'vitest'
import { COMMANDS } from './commands'
import { fuzzyScore, swapLayout } from './fuzzy'
import { MockServer, readSse } from './sse'
import type { SseEvent } from './types'

describe('fuzzy', () => {
  it('matches prefix, subsequence and keywords', () => {
    expect(fuzzyScore('Сегодня', 'сег')).toBe(1)
    expect(fuzzyScore('Следующие действия', 'сд')).toBeGreaterThan(0)
    expect(fuzzyScore('Память', 'memory', ['memory'])).toBe(1)
    expect(fuzzyScore('Цели', 'xyz')).toBe(0)
  })
  it('finds a query typed in the wrong layout', () => {
    expect(swapLayout('ctujlyz')).toBe('сегодня')
    expect(fuzzyScore('Сегодня', 'ctujlyz')).toBe(1)
  })
  it('has about 20 commands with unique ids', () => {
    expect(COMMANDS.length).toBeGreaterThanOrEqual(20)
    expect(new Set(COMMANDS.map((c) => c.id)).size).toBe(COMMANDS.length)
  })
})

describe('mock SSE', () => {
  it('streams tools, tokens, approval and done', async () => {
    const server = new MockServer()
    const events: SseEvent[] = []
    for await (const ev of readSse(server.stream('Обнови заметку', { tokenMs: 0 }))) {
      events.push(ev)
      if (ev.event === 'approval') server.decide(ev.data.id, 'allow')
    }
    const kinds = events.map((e) => e.event)
    expect(kinds[0]).toBe('tool')
    expect(kinds).toContain('token')
    expect(kinds).toContain('approval_result')
    expect(kinds.at(-1)).toBe('done')
  })
  it('auto-allows later approvals after «allow for this thread»', async () => {
    const server = new MockServer()
    for await (const ev of readSse(server.stream('заметка', { tokenMs: 0 })))
      if (ev.event === 'approval') server.decide(ev.data.id, 'allow-thread')
    const second: SseEvent[] = []
    for await (const ev of readSse(server.stream('заметка', { tokenMs: 0 }))) second.push(ev)
    const approval = second.find((e) => e.event === 'approval')
    expect(approval?.event === 'approval' && approval.data.status).toBe('auto')
  })
})
