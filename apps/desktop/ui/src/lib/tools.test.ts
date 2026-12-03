// Spec: tool-display-names (the desktop copy of the catalog), humane-error-texts.
import { describe, expect, it } from 'vitest'
import catalog from '@/lib/catalog.gen.json'
import { approval, toolCall } from '@/lib/chat/view-models'
import { describeError, humanError } from '@/lib/errors'
import { hasToolName, toolName } from '@/lib/tools'

describe('tool display names', () => {
  it('every catalog tool has a Russian name and description', () => {
    for (const [id, t] of Object.entries(catalog.tools)) {
      expect(t.name, id).toMatch(/[а-яё]/i)
      expect(t.about, id).not.toBe('')
    }
  })

  it('built-in, MCP and unknown tools', () => {
    expect(toolName('reminder_add')).toBe('Поставить напоминание')
    expect(toolName('interaction_add')).toBe('Записать встречу')
    expect(toolName('mcp__github__get_me')).toBe('github · get me')
    expect(toolName('brand_new')).toBe('brand_new')
    expect(hasToolName('goal_checkin')).toBe(true)
    expect(hasToolName('brand_new')).toBe(false)
  })

  it('approval cards and collapsed lines use the name, not the id', () => {
    const card = approval({ callId: 'c', tool: 'project_create', args: { name: 'Отчёт' }, risk: 'write', status: 'pending' } as never)
    expect(card.title).toBe('Создать проект')
    const line = toolCall({ callId: 'c', tool: 'goal_checkin', args: {}, status: 'ok' } as never)
    expect(line.label).toBe('Отметить прогресс по цели')
  })
})

describe('human error texts', () => {
  it('codes, aliases and unknown codes; raw text only for details', () => {
    const e = humanError('rate_limited', 'slow down')
    expect(e.code).toBe('rate_limit')
    expect(e.text).not.toContain('[')
    expect(e.raw).toBe('[rate_limited] slow down')
    expect(humanError('keychain_timeout').title).toBe('Связка ключей macOS не ответила вовремя.')
    expect(humanError('weird_new_code', 'x').code).toBe('internal')
    expect(describeError({ code: 'not_found', message: 'unknown route' }).code).toBe('service_outdated')
    expect(describeError(new Error('boom')).raw).toBe('boom')
  })
})
