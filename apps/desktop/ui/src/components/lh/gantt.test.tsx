// Spec: add-gantt / plan-gantt — the «План» tab against the fake app bridge.
import { fireEvent, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { dragChange, type PlanBar } from '@/lib/plan'
import { called, renderApp } from '@/test-utils'
import { RUN } from '@/testing/goals-fixtures'
import { PLAN } from '@/testing/plan-fixtures'

const open = async (mode: 'simple' | 'extended' = 'simple') => {
  const r = renderApp({ productivity: true, goals: [RUN], plans: { 'goal:g-run': PLAN } }, { hash: '#/goals/g-run', mode })
  await userEvent.setup().click(await screen.findByRole('tab', { name: 'План' }))
  await screen.findByTestId('plan')
  return r
}

const bar = (name: RegExp) => screen.getByRole('button', { name })

describe('Plan tab', () => {
  it('bars, milestones, today line and overload', async () => {
    await open()
    const chart = screen.getByRole('group', { name: 'План «Пробежать полумарафон»' })
    expect(within(chart).getAllByTestId('gantt-bar')).toHaveLength(5)
    expect(bar(/Составить план тренировок: 1 дек – 3 дек, срок 2 дек, отставание 1 день/)).toBeInTheDocument()
    expect(screen.getByRole('img', { name: /Встреча: Встреча с тренером, 4 дек 10:00/ })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /Ключевой результат: Длинная пробежка 20 км, 20 дек/ })).toBeInTheDocument()
    expect(within(chart).getByText('Сегодня')).toBeInTheDocument()
    expect(screen.getByTestId('week-loads')).toHaveTextContent('30 ноя – 6 дек: 32 ч из 30 ч, встречи 3 ч — перегруз')
    expect(within(chart).getAllByTestId('link-confirmed')).toHaveLength(1)
    expect(within(chart).getAllByTestId('link-proposed')).toHaveLength(1)
  })

  it('keyboard moves a bar and the toast undoes it', async () => {
    const { fake } = await open()
    const b = bar(/Записаться на забег/)
    b.focus()
    fireEvent.keyDown(b, { key: 'ArrowRight' })
    await waitFor(() => expect(called(fake, 'plan_task_change')).toEqual([{ id: 't-sign', change: { planned_start: '2026-12-02', due: '2026-12-11' } }]))
    fireEvent.keyDown(bar(/Записаться на забег/), { key: 'ArrowRight', shiftKey: true })
    await waitFor(() => expect(called(fake, 'plan_task_change')[1]).toEqual({ id: 't-sign', change: { due: '2026-12-12' } }))
    const undo = (await screen.findAllByRole('button', { name: 'Отменить' }))[0]
    await userEvent.setup().click(undo)
    await waitFor(() => expect(called(fake, 'undo_action')).toHaveLength(1))
  })

  it('drag semantics: the bar moves start and due, the edge only the due date', () => {
    const b = PLAN.bars[4] as PlanBar
    expect(dragChange(b, 'move', 3)).toEqual({ planned_start: '2026-12-04', due: '2026-12-13' })
    expect(dragChange(b, 'resize', -2)).toEqual({ due: '2026-12-08' })
    expect(dragChange(b, 'resize', -20)).toBeNull()
    expect(dragChange({ ...b, due: undefined }, 'move', 1)).toEqual({ planned_start: '2026-12-02' })
  })

  it('pointer drag of a bar', async () => {
    const { fake } = await open()
    const body = bar(/Записаться на забег/).querySelector('.gantt-bar-body')!
    const svg = body.closest('svg')!
    fireEvent.pointerDown(body, { clientX: 100, pointerId: 1 })
    fireEvent.pointerMove(svg, { clientX: 148, pointerId: 1 })
    fireEvent.pointerUp(svg, { clientX: 148, pointerId: 1 })
    await waitFor(() => expect(called(fake, 'plan_task_change')).toEqual([{ id: 't-sign', change: { planned_start: '2026-12-04', due: '2026-12-13' } }]))
  })

  it('table view edits dates', async () => {
    const { fake } = await open()
    const user = userEvent.setup()
    await user.click(screen.getByRole('button', { name: 'Таблица' }))
    expect(screen.getAllByTestId('plan-row')).toHaveLength(5)
    const due = screen.getByLabelText('Срок «Записаться на забег»')
    fireEvent.change(due, { target: { value: '2026-12-12' } })
    fireEvent.blur(due)
    await waitFor(() => expect(called(fake, 'plan_task_change')).toEqual([{ id: 't-sign', change: { due: '2026-12-12' } }]))
    expect(screen.getByText('Начинается раньше, чем закончится задача, которую ждёт')).toBeInTheDocument()
  })

  it('proposed links are confirmed by the user; loops are refused', async () => {
    const { fake } = await open()
    const user = userEvent.setup()
    const proposed = screen.getByTestId('plan-link-proposed')
    expect(proposed).toHaveTextContent('Предложено помощником: сначала кроссовки')
    await user.click(within(proposed).getByRole('button', { name: 'Подтвердить' }))
    await waitFor(() => expect(called(fake, 'plan_link')).toEqual([{ action: 'confirm', taskId: 't-sign', blockedBy: 't-shoes' }]))
    await waitFor(() => expect(screen.queryByTestId('plan-link-proposed')).toBeNull())
    await user.selectOptions(screen.getByRole('combobox', { name: 'Задача' }), 't-plan')
    await user.selectOptions(screen.getByRole('combobox', { name: 'ждёт задачу' }), 't-long')
    await user.click(screen.getByRole('button', { name: 'Связать' }))
    expect(await screen.findByText('Так получится замкнутый круг зависимостей — связь не добавлена.')).toBeInTheDocument()
  })

  it('critical chain only in Extended mode', async () => {
    await open('simple')
    expect(screen.queryByRole('checkbox', { name: 'Критическая цепочка' })).toBeNull()
  })

  it('critical chain toggle in Extended mode', async () => {
    await open('extended')
    const user = userEvent.setup()
    await user.click(screen.getByRole('checkbox', { name: 'Критическая цепочка' }))
    expect(bar(/^Длинная пробежка 15 км:/)).toHaveClass('crit')
  })

  it('milestone added and moved by keyboard', async () => {
    const { fake } = await open()
    const user = userEvent.setup()
    await user.type(screen.getByRole('textbox', { name: 'Название вехи' }), 'Старт')
    fireEvent.change(screen.getByLabelText('Дата вехи'), { target: { value: '2027-01-10' } })
    await user.click(screen.getByRole('button', { name: 'Добавить' }))
    await waitFor(() => expect(called(fake, 'plan_milestone_add')).toEqual([{ milestone: { project_id: 'p-prep', title: 'Старт', date: '2027-01-10' } }]))
    const kr = screen.getByRole('button', { name: /Ключевой результат: Длинная пробежка 20 км/ })
    fireEvent.keyDown(kr, { key: 'ArrowLeft' })
    await waitFor(() => expect(called(fake, 'plan_kr_date')).toEqual([{ id: 'kr-long', dueDate: '2026-12-19' }]))
  })
})
