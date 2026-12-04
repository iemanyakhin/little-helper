// Spec: add-reflection-sankey / reflection-flows — «Куда ушло время» against the fake bridge.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'
import { RUN } from '@/testing/goals-fixtures'
import { FLOWS } from '@/testing/plan-fixtures'

describe('Flows in the weekly review', () => {
  it('a Sankey of the week with totals and a table view', async () => {
    const { fake } = renderApp({ productivity: true, flows: FLOWS }, { hash: '#/review' })
    const panel = await screen.findByTestId('flows')
    const chart = await within(panel).findByRole('img', { name: 'Потоки за 30 ноя – 6 дек 2026' })
    expect(chart.querySelectorAll('.sankey-link')).toHaveLength(11)
    expect(within(panel).getByText('Всего: 20 ч')).toBeInTheDocument()
    expect(called(fake, 'flows_get')[0]).toEqual({ query: { period: 'week', measure: 'hours', view: 'activity', compare: false, goal: undefined } })
    const user = userEvent.setup()
    await user.click(within(panel).getByRole('button', { name: 'Таблица' }))
    expect(within(panel).getByRole('table', { name: 'Потоки таблицей' })).toBeInTheDocument()
  })

  it('measure, view, period and comparison are passed to the daemon', async () => {
    const { fake } = renderApp({ productivity: true, flows: FLOWS }, { hash: '#/review' })
    const panel = await screen.findByTestId('flows')
    const user = userEvent.setup()
    await user.click(within(panel).getByRole('button', { name: 'Количество' }))
    await user.click(within(panel).getByRole('button', { name: 'По целям' }))
    await user.selectOptions(within(panel).getByRole('combobox', { name: 'Период' }), 'cycle')
    await user.click(within(panel).getByRole('checkbox', { name: 'Сравнить с прошлым' }))
    await waitFor(() =>
      expect(called(fake, 'flows_get').at(-1)).toEqual({ query: { period: 'cycle', measure: 'count', view: 'goal', compare: true, goal: undefined } }),
    )
    expect(await within(panel).findByTestId('flows-previous')).toHaveTextContent('Было: 23–29 ноя 2026')
  })

  it('«Привязать» remembers a rule and the meeting leaves the list', async () => {
    const { fake } = renderApp({ productivity: true, flows: FLOWS }, { hash: '#/review' })
    const rows = await screen.findAllByTestId('unassigned-meeting')
    expect(rows).toHaveLength(2)
    expect(rows[0]).toHaveTextContent('Планёрка · 2026-12-01 · 60 мин · 4 участника')
    expect(rows[1]).not.toHaveTextContent('Оля')
    await userEvent.setup().click(within(rows[0]).getByRole('button', { name: 'Привязать' }))
    await waitFor(() => expect(called(fake, 'flow_rule_add')).toEqual([{ rule: { kind: 'title', value: 'Планёрка', project: 'ws:site' } }]))
    await waitFor(() => expect(screen.getAllByTestId('unassigned-meeting')).toHaveLength(1))
  })

  it('observations come from the daemon', async () => {
    renderApp({ productivity: true, flows: FLOWS }, { hash: '#/review' })
    const panel = await screen.findByTestId('flows')
    await within(panel).findByRole('img')
    await userEvent.setup().click(within(panel).getByRole('button', { name: 'Наблюдения' }))
    expect(await within(panel).findByTestId('observation')).toHaveTextContent('Всего за 30 ноя – 6 дек 2026: 20 ч.')
  })
})

describe('Flows in goal reflection', () => {
  it('the goal view highlights the goal', async () => {
    const { fake } = renderApp({ productivity: true, goals: [RUN], flows: FLOWS }, { hash: '#/goals/g-run' })
    await screen.findByRole('heading', { name: 'Куда шло время' })
    await waitFor(() => expect(called(fake, 'flows_get')[0]).toEqual({ query: { period: 'month', measure: 'hours', view: 'goal', compare: false, goal: 'g-run' } }))
  })
})
