// Spec: add-goals / desktop-goals — every scenario against the fake app bridge.
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'
import { PROPOSAL, RUN } from '@/testing/goals-fixtures'

const nav = () => screen.getByRole('navigation', { name: 'Little Helper' })
const ready = () => screen.findByRole('combobox', { name: 'Сообщение' })

describe('Goals screen', () => {
  it('sidebar follows the module part', async () => {
    renderApp({ productivity: true, goalsPart: false })
    await ready()
    expect(await within(nav()).findByRole('link', { name: 'Входящие' })).toBeInTheDocument()
    expect(within(nav()).queryByRole('link', { name: 'Цели' })).toBeNull()
  })

  it('sidebar item opens the goals list when the part is on', async () => {
    renderApp({ productivity: true, goals: [RUN] })
    await ready()
    await userEvent.setup().click(await within(nav()).findByRole('link', { name: 'Цели' }))
    expect(await screen.findByRole('heading', { name: 'Цели', level: 1 })).toBeInTheDocument()
  })

  it('goal cards with progress', async () => {
    renderApp({ productivity: true, goals: [RUN] }, { hash: '#/goals' })
    const card = await screen.findByTestId('goal-card')
    const bar = within(card).getByRole('progressbar')
    expect(bar).toHaveAttribute('aria-valuenow', '57')
    expect(bar).toHaveClass('warn')
    expect(within(card).getByText('Отстаёт')).toBeInTheDocument()
    expect(within(card).getByText(/план 64%/)).toBeInTheDocument()
    expect(within(card).getByText(/Выбрать беговые кроссовки/)).toBeInTheDocument()
  })

  it('new goal from the list', async () => {
    const { fake } = renderApp({ productivity: true }, { hash: '#/goals' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Новая цель' }))
    await user.type(screen.getByRole('textbox', { name: 'Формулировка' }), 'Читать 20 книг')
    await user.type(screen.getByRole('textbox', { name: 'Показатель (необязательно)' }), 'Книги')
    await user.type(screen.getByRole('textbox', { name: 'Цель' }), '20')
    await user.click(screen.getByRole('button', { name: 'Создать' }))
    expect(await screen.findByRole('heading', { name: 'Читать 20 книг', level: 1 })).toBeInTheDocument()
    expect(called(fake, 'goal_create')[0]).toMatchObject({
      goal: { title: 'Читать 20 книг', key_results: [{ title: 'Книги', target: 20 }] },
    })
  })
})

describe('Goal page', () => {
  it('check-in from the goal page', async () => {
    const { fake } = renderApp({ productivity: true, goals: [RUN] }, { hash: '#/goals/g-run' })
    const user = userEvent.setup()
    const field = await screen.findByRole('textbox', { name: 'Новое значение: Длинная пробежка' })
    await user.type(field, '15')
    await user.click(screen.getByRole('button', { name: 'Отметить' }))
    await waitFor(() =>
      expect(screen.getAllByRole('progressbar', { name: /Длинная пробежка/ })[0]).toHaveAttribute('aria-valuenow', '71'),
    )
    expect(called(fake, 'goal_checkin')[0]).toMatchObject({ id: 'g-run', checkin: { value: 15 } })
    expect(screen.getByText('15 / 21 км')).toBeInTheDocument()
  })

  it('accept an analysis', async () => {
    const { fake } = renderApp({ productivity: true, goals: [{ ...RUN, next_action: undefined }], proposal: PROPOSAL }, { hash: '#/goals/g-run' })
    const user = userEvent.setup()
    expect(await screen.findByText(/Следующего действия нет/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Разобрать цель' }))
    const card = await screen.findByTestId('proposal')
    expect(within(card).getByText(/Записаться на забег/)).toBeInTheDocument()
    expect(within(card).getByText(/Если вечером нет сил/)).toBeInTheDocument()
    await user.click(within(card).getByRole('button', { name: 'Принять' }))
    await waitFor(() => expect(screen.queryByTestId('proposal')).toBeNull())
    expect(called(fake, 'goal_accept')).toHaveLength(1)
    expect(screen.getByText('Тренировки в неделю')).toBeInTheDocument()
    const steps = screen.getByRole('list', { name: 'Следующие шаги' })
    expect(within(steps).getByText('Записаться на забег')).toBeInTheDocument()
  })

  it('reflection with the framework questions', async () => {
    const { fake } = renderApp(
      { productivity: true, goals: [{ ...RUN, reflection_questions: ['Что сделано?', 'Сколько раз сработал план «если–то»?'] }] },
      { hash: '#/goals/g-run' },
    )
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Провести рефлексию' }))
    await user.type(screen.getByRole('textbox', { name: 'Что сделано?' }), 'Три пробежки')
    await user.click(screen.getByRole('button', { name: 'Сохранить рефлексию' }))
    expect(await screen.findByText('Итог: Три пробежки')).toBeInTheDocument()
    expect(called(fake, 'goal_reflect')[0]).toMatchObject({
      reflection: { answers: [{ question: 'Что сделано?', answer: 'Три пробежки' }] },
    })
  })
})
