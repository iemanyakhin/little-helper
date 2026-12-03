// Spec: unified-command-search (⌘K over people, facts, conversations, tasks, commands) and the
// P0-7 accessibility fix (axe on the open palette).
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import axe from 'axe-core'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'
import { commandScore, wordStartScore } from '@/lib/fuzzy'

const DATA = {
  people: [
    { id: 'p-ivan', name: 'Иван Петров', aliases: ['Ваня'] },
    { id: 'p-anna', name: 'Анна Смирнова' },
  ],
  facts: [{ id: 'f-gost', text: 'Отчёты пишу по ГОСТ' }],
  tasks: [{ id: 't-1', title: 'Позвонить Ивану про договор' }],
}

async function open(query: string, opts = DATA) {
  const { fake } = renderApp(opts)
  await screen.findByRole('combobox', { name: 'Сообщение' })
  const user = userEvent.setup()
  await user.keyboard('{Meta>}k{/Meta}')
  const dialog = await screen.findByRole('dialog')
  const input = within(dialog).getByRole('combobox', { name: 'Поиск и команды' })
  if (query) await user.type(input, query)
  return { user, dialog, input, fake }
}

const group = (dialog: HTMLElement, name: string) => within(dialog).findByRole('group', { name: new RegExp(`^${name}`) })

describe('unified ⌘K search', () => {
  it('first name finds the person; related tasks are listed; no misleading commands', async () => {
    const { dialog } = await open('Иван')
    const people = await group(dialog, 'Люди')
    expect(within(people).getAllByRole('option').map((o) => o.textContent)).toEqual(['Иван ПетровВаня'])
    expect(within(await group(dialog, 'Дела')).getByRole('option')).toHaveTextContent('Позвонить Ивану про договор')
    expect(within(dialog).queryByText('Скрыть или показать боковую панель')).toBeNull()
    expect(within(dialog).queryByRole('group', { name: 'Команды' })).toBeNull()
    // people first, the document search and «Записать: …» last
    const opts = within(dialog).getAllByRole('option')
    expect(opts[0]).toHaveTextContent('Иван Петров')
    expect(opts.slice(-2).map((o) => o.textContent)).toEqual(['Искать «Иван» в документах↵', 'Записать: «Иван»'])
  })

  it('scattered letters find nothing but the document search and «Записать: …»', async () => {
    const { dialog } = await open('Ивн')
    await waitFor(() => expect(within(dialog).getAllByRole('option')).toHaveLength(2))
    expect(within(dialog).getAllByRole('option').map((o) => o.textContent)).toEqual(['Искать «Ивн» в документах↵', 'Записать: «Ивн»'])
  })

  it('capture_from_palette: «Записать: …» stores the text in the Inbox; the toast undoes it', async () => {
    const { user, dialog, fake } = await open('купить хлеб')
    await user.click(await within(dialog).findByRole('option', { name: 'Записать: «купить хлеб»' }))
    await waitFor(() => expect(called(fake, 'inbox_capture')).toEqual([{ text: 'купить хлеб' }]))
    expect(await screen.findByText('Записано во «Входящие»')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Отменить' }))
    await waitFor(() => expect(called(fake, 'inbox_delete')).toHaveLength(1))
  })

  it('facts by word starts with ё = е; a query in the wrong layout', async () => {
    const { dialog } = await open('отчет')
    expect(within(await group(dialog, 'Память')).getByRole('option')).toHaveTextContent('Отчёты пишу по ГОСТ')
    const p = await open('bdfy')
    expect(within(await group(p.dialog, 'Люди')).getByRole('option')).toHaveTextContent('Иван Петров')
    expect(within(p.dialog).getByText('Раскладка: ищу «иван»')).toBeInTheDocument()
  })

  it('keyboard: arrows move the active option, Enter opens the person', async () => {
    const { user, dialog, input } = await open('Иван')
    await group(dialog, 'Люди')
    const active = () => document.getElementById(input.getAttribute('aria-activedescendant') ?? '')
    expect(active()).toHaveTextContent('Иван Петров')
    await user.keyboard('{ArrowDown}')
    expect(active()).toHaveTextContent('Позвонить Ивану')
    await user.keyboard('{ArrowUp}{Enter}')
    await waitFor(() => expect(window.location.hash).toBe('#/people/p-ivan'))
    expect(screen.queryByRole('dialog')).toBeNull()
  })

  it('an older service without search_all: commands still work', async () => {
    const { dialog } = await open('памя', { ...DATA, missing: ['search_all'] } as typeof DATA)
    await waitFor(() => expect(within(dialog).getAllByRole('option')[0]).toHaveTextContent('Память'))
  })
})

describe('⌘K accessibility (P0-7)', () => {
  it.each(['', 'Иван', 'zzzz'])('aria references exist and axe finds no violations (query «%s»)', async (q) => {
    const { dialog, input } = await open(q)
    if (q === 'Иван') await group(dialog, 'Люди')
    if (q === 'zzzz') await within(dialog).findByText('Искать «zzzz» в документах')
    for (const attr of ['aria-controls', 'aria-activedescendant']) {
      const ref = input.getAttribute(attr)
      if (ref) expect(document.getElementById(ref), attr).not.toBeNull()
    }
    expect(input.getAttribute('aria-controls')).toBeTruthy()
    const r = await axe.run(dialog, { rules: { 'color-contrast': { enabled: false } } })
    expect(r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(' | ')}`)).toEqual([])
  })
})

describe('word-start matching', () => {
  it('never matches scattered letters (Cyrillic)', () => {
    expect(wordStartScore('Скрыть или показать боковую панель', 'Иван')).toBe(0)
    expect(wordStartScore('Сегодня', 'сег')).toBe(1)
    expect(wordStartScore('Еженедельный обзор', 'обз')).toBe(0.8)
    expect(wordStartScore('Следующие действия', 'сд')).toBe(0)
    expect(commandScore('Сегодня', [], 'ctujlyz')).toBe(1)
    expect(commandScore('Память', ['memory'], 'mem')).toBeGreaterThan(0)
  })
})
