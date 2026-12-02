import { describe, expect, it } from 'vitest'
import { cut, findProject, mentionAt, mentionItems, move, parseCommand, slashItems, slashQuery } from './composer'

const commands = [
  { name: 'capture', args: '<текст>', description: 'Записать во Входящие' },
  { name: 'brief', description: 'Сводка' },
]
const tools = [{ name: 'calendar_events', description: 'Read events. More text.', risk: 'read' as const }]

describe('composer', () => {
  it('slash query only at the start and before a space', () => {
    expect(slashQuery('/ca')).toBe('ca')
    expect(slashQuery('/')).toBe('')
    expect(slashQuery('/capture x')).toBeNull()
    expect(slashQuery('a /ca')).toBeNull()
  })

  it('built-in commands parse, other slashes are text', () => {
    expect(parseCommand('/capture купить молоко', ['capture'])).toEqual({ name: 'capture', args: 'купить молоко' })
    expect(parseCommand('/tmp/x', ['capture'])).toBeNull()
  })

  it('mention at the caret', () => {
    expect(mentionAt('позвони @теле', 13)).toEqual({ start: 8, query: 'теле' })
    expect(mentionAt('mail a@b', 8)).toBeNull()
    expect(cut('позвони @теле', 8, 13)).toBe('позвони ')
  })

  it('slash items: commands by prefix, tools by substring', () => {
    const items = slashItems('ca', commands, tools, { commands: 'Команды', tools: 'Инструменты' })
    expect(items.map((i) => i.key)).toEqual(['cmd:capture', 'tool:calendar_events'])
    expect(items[1].hint).toBe('Read events.')
  })

  it('keyboard movement skips disabled items and wraps', () => {
    const items = mentionItems([
      {
        id: 'facts',
        title: 'Память',
        items: [
          { kind: 'fact', id: 'a', title: 'A' },
          { kind: 'fact', id: 'b', title: 'B', private: true, disabled: true },
          { kind: 'fact', id: 'c', title: 'C' },
        ],
      },
    ])
    expect(move(items, 0, 1)).toBe(2)
    expect(move(items, 2, 1)).toBe(0)
    expect(move(items, 0, -1)).toBe(2)
  })

  it('project by name', () => {
    const ps = [
      { id: '1', outcome: 'Запустить сайт' },
      { id: '2', outcome: 'Сайт для мамы' },
    ]
    expect(findProject('запустить сайт', ps)).toEqual({ project: ps[0] })
    expect(findProject('мамы', ps)).toEqual({ project: ps[1] })
    expect(findProject('сайт', ps)).toEqual({ error: 'many' })
    expect(findProject('-', ps)).toEqual({ project: null })
  })
})
