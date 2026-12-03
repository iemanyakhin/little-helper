// memory-ui scenarios on the new Memory screen, against the fake app bridge.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'

const factCard = async (text: string) => (await screen.findByText(text, { selector: 'p' })).closest('li')!

/** memory-ux-p1: a fact's secondary actions are in its «…» menu. */
async function more(user: ReturnType<typeof userEvent.setup>, card: HTMLElement, item: string) {
  await user.click(within(card).getByTestId('fact-more'))
  await user.click(await screen.findByRole('menuitem', { name: item }))
}

describe('memory screen', () => {
  it('edit from the screen', async () => {
    renderApp({ facts: [{ text: 'Живёт в Москве' }, { text: 'Любит чай', kind: 'preference' }] }, { hash: '#/memory' })
    const user = userEvent.setup()
    const card = await factCard('Живёт в Москве')
    await user.click(within(card).getByRole('button', { name: 'Исправить' }))
    const box = screen.getByRole('textbox', { name: 'Текст факта' })
    await user.clear(box)
    await user.type(box, 'Живёт в Казани')
    await user.click(screen.getByRole('button', { name: 'Сохранить' }))
    // the list shows the new text and the fact's history shows the old one
    const edited = await factCard('Живёт в Казани')
    expect(screen.queryByText('Живёт в Москве', { selector: 'p' })).not.toBeInTheDocument()
    const history = await within(edited).findByRole('list', { name: 'История' })
    const items = within(history).getAllByTestId('history-item')
    expect(items.map((i) => i.textContent)).toEqual([
      expect.stringMatching(/^\d\d\.\d\d\.\d{4} – \d\d\.\d\d\.\d{4}: Живёт в Москве$/),
      expect.stringMatching(/^с \d\d\.\d\d\.\d{4}: Живёт в Казани$/),
    ])
  })

  it('source link', async () => {
    renderApp(
      {
        facts: [
          { text: 'Пишу отчёты по ГОСТ' },
          { text: 'Живёт в Казани', source: { type: 'thread', thread_id: 'th-42', seq: 2 } },
        ],
        threads: [
          {
            id: 'th-42',
            title: 'Переезд',
            events: [
              { type: 'user_message', text: 'Я переехал в Казань' },
              { type: 'turn_started', turn_id: 't', model: 'm' },
              { type: 'assistant_message', turn_id: 't', text: 'Запомню.', partial: false },
              { type: 'turn_finished', turn_id: 't' },
            ],
          },
        ],
      },
      { hash: '#/memory' },
    )
    const user = userEvent.setup()
    expect(within(await factCard('Пишу отчёты по ГОСТ')).getByText('добавлено вручную')).toBeInTheDocument()
    await user.click(within(await factCard('Живёт в Казани')).getByRole('button', { name: 'из разговора' }))
    // the chat opens at the thread the fact came from, the event highlighted
    expect(window.location.hash).toBe('#/chat/th-42/2')
    const log = await screen.findByRole('log')
    await within(log).findByText('Я переехал в Казань')
    await waitFor(() => expect(log.querySelector('[data-highlight]')).toHaveAttribute('data-seq', '1'))
  })

  it('accept a replacement', async () => {
    const { fake } = renderApp(
      {
        facts: [{ id: 'f-msk', text: 'Живёт в Москве' }],
        candidates: [
          {
            id: 'c1',
            text: 'Живёт в Казани',
            source: { type: 'thread', thread_id: 'th-1', seq: 3 },
            replaces: 'f-msk',
            replaces_text: 'Живёт в Москве',
          },
        ],
      },
      { hash: '#/memory' },
    )
    const user = userEvent.setup()
    // the sidebar shows the number of pending candidates
    const nav = await screen.findByRole('navigation', { name: 'Little Helper' })
    expect(await within(nav).findByLabelText('Предложено запомнить: 1')).toBeInTheDocument()
    await user.click(await screen.findByRole('tab', { name: 'Предложено запомнить (1)' }))
    const cand = screen.getByTestId('candidate')
    expect(cand).toHaveTextContent('заменит: «Живёт в Москве»')
    // the text is shown as text; «Исправить» makes it editable
    expect(within(cand).queryByRole('textbox')).toBeNull()
    await user.click(within(cand).getByRole('button', { name: 'Исправить' }))
    const box = within(cand).getByRole('textbox')
    await user.clear(box)
    await user.type(box, 'Живёт в Казани с ноября')
    await user.click(within(cand).getByRole('button', { name: 'Запомнить' }))
    await waitFor(() => expect(within(nav).queryByLabelText(/Предложено запомнить/)).not.toBeInTheDocument())
    expect(called(fake, 'memory_accept')[0]).toEqual({ id: 'c1', text: 'Живёт в Казани с ноября' })
    await user.click(screen.getByRole('tab', { name: 'Факты' }))
    // the new fact is current and the Moscow fact appears in its history
    const card = await factCard('Живёт в Казани с ноября')
    expect(screen.queryByText('Живёт в Москве', { selector: 'p' })).not.toBeInTheDocument()
    await more(user, card, 'История')
    expect(await within(card).findByText(/: Живёт в Москве$/)).toBeInTheDocument()
  })

  it('reject removes the candidate; MCP candidates name their client', async () => {
    const { fake } = renderApp(
      { candidates: [{ id: 'c2', text: 'Не пьёт кофе', source: { type: 'mcp', client: 'claude-code' } }] },
      { hash: '#/memory' },
    )
    const user = userEvent.setup()
    await user.click(await screen.findByRole('tab', { name: 'Предложено запомнить (1)' }))
    expect(screen.getByTestId('candidate')).toHaveTextContent('предложено агентом claude-code')
    await user.click(screen.getByRole('button', { name: 'Не запоминать' }))
    await screen.findByRole('tab', { name: 'Предложено запомнить (0)' })
    expect(called(fake, 'memory_reject')[0]).toEqual({ id: 'c2' })
  })

  it('erase asks for confirmation naming the fact', async () => {
    const { fake } = renderApp({ facts: [{ text: 'Секрет' }] }, { hash: '#/memory' })
    const user = userEvent.setup()
    // memory-ux-p1: «Удалить навсегда…» only in the «…» menu, with a confirmation
    expect(within(await factCard('Секрет')).getAllByRole('button').map((b) => b.textContent || b.getAttribute('aria-label'))).toEqual([
      'Исправить',
      'Ещё действия с фактом «Секрет»',
    ])
    await more(user, await factCard('Секрет'), 'Удалить навсегда…')
    const dialog = await screen.findByRole('dialog', { name: 'Удалить факт навсегда?' })
    expect(dialog).toHaveTextContent('Секрет')
    await user.click(within(dialog).getByRole('button', { name: 'Отмена' }))
    expect(called(fake, 'memory_erase')).toHaveLength(0)
    await more(user, await factCard('Секрет'), 'Удалить навсегда…')
    await user.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Удалить навсегда' }))
    await screen.findByText('Пока ничего не запомнено')
    expect(called(fake, 'memory_erase')).toHaveLength(1)
  })

  it('forget, pin and private', async () => {
    const { fake } = renderApp({ facts: [{ text: 'Любит чай' }, { text: 'Живёт в Казани' }] }, { hash: '#/memory' })
    const user = userEvent.setup()
    const card = await factCard('Любит чай')
    await more(user, card, 'Закрепить')
    expect(await within(card).findByText('закреплён')).toBeInTheDocument()
    await more(user, card, 'Только для моделей на этом Mac')
    expect(await within(card).findByText('приватный')).toBeInTheDocument()
    await more(user, card, 'Больше не учитывать')
    expect(await screen.findByText(/Больше не учитываю: «Любит чай»/)).toBeInTheDocument()
    await waitFor(() => expect(screen.queryByText('Любит чай', { selector: 'p' })).not.toBeInTheDocument())
    expect(called(fake, 'memory_forget')).toHaveLength(1)
  })

  it('search and kind filter', async () => {
    renderApp(
      {
        facts: [
          { text: 'Живёт в Казани' },
          { text: 'Любит чай', kind: 'preference' },
          { text: 'Сестру зовут Аня', kind: 'person' },
        ],
      },
      { hash: '#/memory' },
    )
    const user = userEvent.setup()
    await factCard('Любит чай')
    await user.type(screen.getByRole('searchbox', { name: 'Найти факт…' }), 'казан')
    expect(screen.getAllByTestId('fact')).toHaveLength(1)
    await user.clear(screen.getByRole('searchbox'))
    await user.selectOptions(screen.getByRole('combobox', { name: 'Вид факта' }), 'person')
    expect(screen.getAllByTestId('fact').map((f) => f.querySelector('p')!.textContent)).toEqual(['Сестру зовут Аня'])
    await user.type(screen.getByRole('searchbox'), 'чай')
    expect(screen.getByText('Ничего не найдено')).toBeInTheDocument()
  })
})
