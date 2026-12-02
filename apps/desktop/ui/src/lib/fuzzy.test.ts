import { describe, expect, it } from 'vitest'
import { COMMANDS } from '@/app/commands'
import { fuzzyScore, swapLayout } from './fuzzy'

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
  it('commands have unique ids', () => {
    expect(new Set(COMMANDS.map((c) => c.id)).size).toBe(COMMANDS.length)
  })
})
