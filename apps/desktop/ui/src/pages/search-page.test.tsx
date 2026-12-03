// Spec: add-search-ui / desktop-search — every scenario against the fake app bridge.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { marked } from '@/lib/search'
import { called, renderApp } from '@/test-utils'
import { FILES, PROJECT_DIR, Q4_WORKSPACE } from '@/testing/search-fixtures'

const nav = () => screen.getByRole('navigation', { name: 'Little Helper' })
const ready = () => screen.findByRole('combobox', { name: 'Сообщение' })

describe('Search screen', () => {
  it('the route opens the search screen (nav-v2: no sidebar item, ⌘K leads here)', async () => {
    renderApp({ files: FILES })
    await ready()
    expect(within(nav()).queryByRole('link', { name: 'Поиск' })).toBeNull()
    window.location.hash = '#/search'
    expect(await screen.findByRole('heading', { name: 'Поиск по документам', level: 1 })).toBeInTheDocument()
    expect(screen.getByRole('searchbox', { name: 'Что найти' })).toHaveFocus()
    expect(await screen.findByText(/В индексе 4 файла из 2 папок/)).toBeInTheDocument()
  })

  it('results grouped by file with locators', async () => {
    const { fake } = renderApp({ files: FILES }, { hash: '#/search' })
    const user = userEvent.setup()
    await user.type(await screen.findByRole('searchbox', { name: 'Что найти' }), 'итоговый бюджет')
    await user.click(screen.getByRole('button', { name: 'Найти' }))
    const groups = await screen.findAllByTestId('search-group')
    expect(groups.map((g) => within(g).getByRole('heading').textContent)).toEqual(['Бюджет.xlsx', 'Заметки.md'])
    const first = within(groups[0])
    expect(first.getAllByTestId('search-hit')[0]).toHaveTextContent('Лист1!A4')
    expect(first.getAllByTestId('search-hit')[0]).toHaveTextContent('Итоговый бюджет')
    // matched words are marked
    expect(groups[0].querySelectorAll('mark')[0]).toHaveTextContent('Итоговый')
    expect(first.getByText('~/Projects/Аналитика продаж Q4')).toBeInTheDocument()
    expect(screen.getByRole('status')).toHaveTextContent('Найдено в 2 файлах')
    expect(window.location.hash).toBe(`#/search/${encodeURIComponent('итоговый бюджет')}`)
    expect(called(fake, 'search_query').at(-1)).toEqual({ query: 'итоговый бюджет', project: null, kinds: [] })
  })

  it('filter by type and project', async () => {
    const { fake } = renderApp({ files: FILES, workspaces: [Q4_WORKSPACE] }, { hash: '#/search/budget' })
    const user = userEvent.setup()
    expect(await screen.findAllByTestId('search-group')).toHaveLength(1)
    await user.click(screen.getByRole('button', { name: 'PDF' }))
    await waitFor(() => expect(called(fake, 'search_query').at(-1)).toMatchObject({ kinds: ['pdf'] }))
    expect(screen.getByRole('button', { name: 'PDF' })).toHaveAttribute('aria-pressed', 'true')
    await user.click(screen.getByRole('button', { name: 'Все' }))
    await user.clear(screen.getByRole('searchbox', { name: 'Что найти' }))
    await user.type(screen.getByRole('searchbox', { name: 'Что найти' }), 'тариф')
    await user.selectOptions(await screen.findByRole('combobox', { name: 'Проект' }), 'ws-q4')
    await waitFor(() => expect(called(fake, 'search_query').at(-1)).toEqual({ query: 'тариф', project: 'ws-q4', kinds: [] }))
    const groups = await screen.findAllByTestId('search-group')
    expect(within(groups[0]).getByRole('heading')).toHaveTextContent('Встреча.pptx')
    expect(groups[0]).toHaveTextContent('Аналитика продаж Q4')
    expect(groups[0]).toHaveTextContent('слайд 2 › «Содержимое»')
  })

  it('open file and reveal in Finder', async () => {
    const { fake } = renderApp({ files: FILES }, { hash: `#/search/${encodeURIComponent('итоговый бюджет')}` })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Открыть «Бюджет.xlsx»' }))
    await user.click(screen.getByRole('button', { name: 'Показать «Бюджет.xlsx» в Finder' }))
    expect(called(fake, 'search_open')).toEqual([
      { path: `${PROJECT_DIR}/Бюджет.xlsx`, reveal: false },
      { path: `${PROJECT_DIR}/Бюджет.xlsx`, reveal: true },
    ])
  })

  it('nothing found says so', async () => {
    renderApp({ files: FILES }, { hash: '#/search/логистика' })
    expect(await screen.findByText(/Ничего не нашлось/)).toBeInTheDocument()
  })

  it('⌘K search mode sends the typed words to the search', async () => {
    renderApp({ files: FILES })
    await ready()
    const user = userEvent.setup()
    await user.keyboard('{Meta>}k{/Meta}')
    const dialog = await screen.findByRole('dialog')
    await user.type(within(dialog).getByRole('combobox'), 'итоговый бюджет')
    await user.click(await within(dialog).findByRole('option', { name: /Искать «итоговый бюджет» в документах/ }))
    expect(await screen.findByRole('heading', { name: 'Поиск по документам', level: 1 })).toBeInTheDocument()
    expect(await screen.findAllByTestId('search-group')).toHaveLength(2)
    expect(screen.getByRole('searchbox', { name: 'Что найти' })).toHaveValue('итоговый бюджет')
  })

  it('Extended mode shows the index status', async () => {
    const { fake } = renderApp({ files: FILES }, { hash: '#/search', mode: 'extended' })
    const panel = await screen.findByTestId('index-panel')
    expect(panel).toHaveTextContent('Готов')
    expect(panel).toHaveTextContent('4 файла')
    expect(panel).toHaveTextContent('следит за изменениями')
    expect(panel).toHaveTextContent(PROJECT_DIR)
    const user = userEvent.setup()
    await user.type(within(panel).getByRole('textbox', { name: 'Путь к папке' }), '~/Documents/Отчёты')
    await user.click(within(panel).getByRole('button', { name: 'Добавить' }))
    expect(called(fake, 'index_add_root')).toEqual([{ path: '~/Documents/Отчёты' }])
    await user.click(within(panel).getByRole('button', { name: `Не индексировать ${PROJECT_DIR}` }))
    expect(called(fake, 'index_remove_root')).toEqual([{ path: PROJECT_DIR }])
    await user.click(within(panel).getByRole('button', { name: 'Перестроить' }))
    expect(called(fake, 'index_rebuild')).toHaveLength(1)
  })

  it('Simple mode hides the index panel', async () => {
    renderApp({ files: FILES }, { hash: '#/search' })
    await screen.findByRole('heading', { name: 'Поиск по документам', level: 1 })
    expect(screen.queryByTestId('index-panel')).toBeNull()
  })

  it('highlight ranges split the snippet', () => {
    expect(marked('итог бюджет', [[5, 11]])).toEqual([
      { text: 'итог ', hit: false },
      { text: 'бюджет', hit: true },
    ])
    expect(marked('abc', [[2, 9]])).toEqual([{ text: 'abc', hit: false }])
  })
})
