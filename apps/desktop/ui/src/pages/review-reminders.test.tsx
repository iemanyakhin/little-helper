// add-tasks-weekly-review §4 and add-reminders §5 (desktop): the weekly review screen, reminder
// toasts and list, «Напомнить» on a task, per-goal reminders, the progress chart and the
// settings sections — against the fake app bridge.
import { act, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'
import { RUN } from '@/testing/goals-fixtures'

const nav = () => screen.getByRole('navigation', { name: 'Little Helper' })

const TASKS = [
  { id: 't-1', title: 'Позвонить в клинику', contexts: ['@телефон'] },
  { id: 't-2', title: 'Купить подарок', contexts: [] },
  { id: 't-3', title: 'Ответ от бухгалтера', status: 'waiting', waiting_on: 'Марина', contexts: [] },
]

describe('weekly review screen', () => {
  it('review_steps_wizard: start, accept with a title and a date, skip, step done, finish', async () => {
    const { fake } = renderApp(
      { productivity: true, tasks: TASKS, stalledProjects: [{ id: 'p-1', outcome: 'Ремонт кухни' }] },
      { hash: '#/review' },
    )
    const user = userEvent.setup()
    // the sidebar shows the screen while the part is on
    await screen.findByRole('navigation', { name: 'Little Helper' })
    // nav-v2: the review has no sidebar item; Today stands for it
    expect(await within(nav()).findByRole('link', { name: 'Сегодня' })).toHaveAttribute('aria-current', 'page')
    await user.click(await screen.findByRole('button', { name: 'Начать обзор' }))
    expect(await screen.findByTestId('review-intro')).toHaveTextContent('Еженедельный обзор')
    const steps = screen.getByRole('navigation', { name: 'Шаги обзора' })
    expect(within(steps).getAllByRole('button')).toHaveLength(7)
    expect(within(steps).getByRole('button', { name: 'Входящие' })).toHaveAttribute('aria-current', 'step')
    expect(screen.getByText('Шаг 1 из 7 · без предложений')).toBeInTheDocument()

    // step 1 → 2: the actions with proposals computed by code
    await user.click(screen.getByRole('button', { name: 'Шаг пройден' }))
    await waitFor(() => expect(called(fake, 'review_step_done')).toHaveLength(1))
    const step = await screen.findByTestId('review-step')
    expect(within(step).getByRole('heading', { name: 'Действия: просрочено и срок на неделе' })).toBeInTheDocument()
    const first = within(step).getByRole('group', { name: 'Позвонить в клинику' })
    await user.click(within(first).getByRole('button', { name: 'Сделано' }))
    await waitFor(() => expect(called(fake, 'review_accept')[0]).toMatchObject({ proposal: '1', title: null, date: null }))
    expect(fake.tasks.get('t-1')!.status).toBe('done')
    // the other proposals of the entry were alternatives
    expect(await within(first).findByText('✓ принято')).toBeInTheDocument()
    expect(within(first).queryByRole('button', { name: 'Снять' })).toBeNull()
    // defer with another date from the picker
    const gift = within(step).getByRole('group', { name: 'Купить подарок' })
    const date = within(gift).getByLabelText('Новая дата: Купить подарок')
    await user.clear(date)
    await user.type(date, '2026-12-20')
    await user.click(within(gift).getByRole('button', { name: /^Перенести на .*20 дек/ }))
    await waitFor(() => expect(called(fake, 'review_accept')[1]).toMatchObject({ date: '2026-12-20' }))
    // waiting: skip the entry
    await user.click(within(steps).getByRole('button', { name: 'Ожидаю' }))
    const wait = await screen.findByRole('group', { name: 'Ответ от бухгалтера' })
    expect(wait).toHaveTextContent('ждём: Марина')
    await user.click(within(wait).getByRole('button', { name: 'Пропустить' }))
    await waitFor(() => expect(called(fake, 'review_skip')).toHaveLength(1))

    // projects: a next action needs a title
    await user.click(within(steps).getByRole('button', { name: 'Проекты без следующего действия' }))
    const proj = await screen.findByRole('group', { name: 'Ремонт кухни' })
    const accept = within(proj).getByRole('button', { name: 'Задать следующее действие' })
    expect(accept).toBeDisabled()
    await user.type(within(proj).getByRole('textbox', { name: 'Следующее действие: Ремонт кухни' }), 'Позвонить Олегу')
    await user.click(accept)
    await waitFor(() => expect(called(fake, 'review_accept')[2]).toMatchObject({ title: 'Позвонить Олегу' }))
    expect([...fake.tasks.values()].some((t) => t.title === 'Позвонить Олегу' && t.project_id === 'p-1')).toBe(true)

    // the last step finishes the review
    await user.click(within(steps).getByRole('button', { name: 'Цели' }))
    await user.click(await screen.findByRole('button', { name: 'Завершить обзор' }))
    expect(await screen.findByTestId('review-done')).toHaveTextContent('закрыто 1 · перенесено 1 · новых действий 1 · пропущено 1')
  })

  it('review_continue_or_restart: an open review from an earlier day asks to continue or start over', async () => {
    const old = {
      id: 'rv-old',
      status: 'open',
      trigger: 'manual',
      created_at: '2026-12-02T09:00:00Z',
      updated_at: '2026-12-02T09:00:00Z',
      as_of: '2026-12-02T12:00:00+03:00',
      tone: 'neutral',
      intro: 'Еженедельный обзор, 2 декабря.',
      source: 'template',
      steps: [{ id: 'inbox', title: 'Входящие', question: 'Разберём?', entries: [], done: false }],
      outcome: { accepted: 0, skipped: 0, failed: 0, completed: 0, deferred: 0, dropped: 0, next_actions: 0 },
      deliveries: [],
    }
    const { fake } = renderApp({ productivity: true, review: old }, { hash: '#/review' })
    const user = userEvent.setup()
    const ask = await screen.findByTestId('review-continued')
    expect(ask).toHaveTextContent('Этот обзор начат 2 декабря')
    // «Продолжить» keeps it and hides the question
    await user.click(within(ask).getByRole('button', { name: 'Продолжить' }))
    expect(screen.queryByTestId('review-continued')).not.toBeInTheDocument()
    expect(screen.getByTestId('review-intro')).toHaveTextContent('2 декабря')
    expect(called(fake, 'review_start')).toHaveLength(0)
  })

  it('review_continue_or_restart: «Начать заново» starts a fresh review', async () => {
    const old = {
      id: 'rv-old',
      status: 'open',
      trigger: 'manual',
      created_at: '2026-12-02T09:00:00Z',
      updated_at: '2026-12-02T09:00:00Z',
      as_of: '2026-12-02T12:00:00+03:00',
      tone: 'neutral',
      intro: 'Еженедельный обзор, 2 декабря.',
      source: 'template',
      steps: [{ id: 'inbox', title: 'Входящие', question: 'Разберём?', entries: [], done: false }],
      outcome: { accepted: 0, skipped: 0, failed: 0, completed: 0, deferred: 0, dropped: 0, next_actions: 0 },
      deliveries: [],
    }
    const { fake } = renderApp({ productivity: true, review: old }, { hash: '#/review' })
    const user = userEvent.setup()
    const ask = await screen.findByTestId('review-continued')
    await user.click(within(ask).getByRole('button', { name: 'Начать заново' }))
    await waitFor(() => expect(called(fake, 'review_start')).toEqual([{ fresh: true }]))
    await waitFor(() => expect(screen.getByTestId('review-intro')).not.toHaveTextContent('2 декабря'))
  })

  it('an open review is continued; the module off shows the daemon error', async () => {
    renderApp({ productivity: false }, { hash: '#/review' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Начать обзор' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Эта часть помощника выключена. Включите её в Настройках → Модули.')
  })
})

describe('reminders in the app', () => {
  it('reminder_event_toast: a delivered reminder is a toast; a late one says when it was due', async () => {
    const { fake } = renderApp({})
    await screen.findByRole('combobox', { name: 'Сообщение' })
    act(() =>
      fake.emit('reminder', {
        id: 'r1',
        kind: 'explicit',
        text: 'позвонить Олегу',
        due: '2026-12-02T10:00:00+03:00',
        status: 'delivered',
        late: true,
        created_at: '',
      }),
    )
    expect(await screen.findByText('Напоминание')).toBeInTheDocument()
    expect(screen.getByText(/позвонить Олегу \(было на .*10:00\)/)).toBeInTheDocument()
  })

  it('review_ready_toast opens the review screen', async () => {
    const { fake } = renderApp({ productivity: true })
    await screen.findByRole('combobox', { name: 'Сообщение' })
    act(() => fake.emit('review-ready', 'rv-1'))
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Открыть' }))
    expect(await screen.findByRole('heading', { level: 1, name: 'Итоги недели' })).toBeInTheDocument()
  })

  it('reminder_list_and_cancel on Today; «Напомнить» on a task', async () => {
    const { fake } = renderApp(
      {
        productivity: true,
        tasks: TASKS,
        reminders: [
          { id: 'r-1', text: 'Позвонить маме', due: '2026-12-03T10:00:00+03:00' },
          { id: 'r-2', text: 'Полить цветы', due: '2026-12-02T21:30:00+03:00', status: 'held', held_until: '2026-12-03T09:00:00+03:00' },
          { id: 'r-3', text: 'Старое', due: '2026-11-30T10:00:00+03:00', status: 'delivered', delivered_at: '2026-11-30T10:00:05+03:00' },
        ],
      },
      { hash: '#/today' },
    )
    const user = userEvent.setup()
    const section = await screen.findByTestId('reminders')
    const upcoming = await within(section).findByRole('list', { name: 'Скоро' })
    expect(within(upcoming).getAllByTestId('reminder').map((r) => r.textContent)).toEqual([
      expect.stringContaining('Полить цветы'),
      expect.stringContaining('Позвонить маме'),
    ])
    expect(upcoming).toHaveTextContent('ждёт конца тихих часов')
    expect(within(section).getByText('Доставленные (1)')).toBeInTheDocument()
    await user.click(within(upcoming).getByRole('button', { name: 'Отменить напоминание «Позвонить маме»' }))
    await waitFor(() => expect(within(upcoming).getAllByTestId('reminder')).toHaveLength(1))
    expect(fake.reminders.get('r-1')!.status).toBe('cancelled')

    // «Напомнить» on a next action: the phrase goes to the daemon, which computes the moment
    await user.click(await screen.findByRole('button', { name: 'Напомнить: Позвонить в клинику' }))
    const form = await screen.findByRole('form', { name: 'Напомнить: Позвонить в клинику' })
    await user.type(within(form).getByRole('textbox', { name: 'Когда' }), 'завтра в 10')
    await user.click(within(form).getByRole('button', { name: 'Поставить' }))
    await waitFor(() => expect(called(fake, 'reminder_add')[0]).toEqual({ text: 'Позвонить в клинику', when: 'завтра в 10' }))
    expect(await screen.findByText('Напомню завтра, 10:00')).toBeInTheDocument()
  })
})

describe('goal page', () => {
  it('progress_chart_card shows the metric history against the target', async () => {
    renderApp({ productivity: true, goals: [RUN] }, { hash: '#/goals/g-run' })
    const card = await screen.findByTestId('progress-chart')
    expect(within(card).getByRole('img', { name: 'Длинная пробежка по отметкам: 8 → 10 → 12; цель — 21 км' })).toBeInTheDocument()
    expect(card).toHaveTextContent('3 отметки · пунктир — цель')
  })

  it('goal_nudges: as in settings, or the goal own tone, frequency and channels', async () => {
    const { fake } = renderApp({ productivity: true, goals: [RUN] }, { hash: '#/goals/g-run' })
    const user = userEvent.setup()
    const box = await screen.findByTestId('goal-nudges')
    const mode = within(box).getByRole('combobox', { name: 'Напоминания по цели' })
    expect(mode).toHaveDisplayValue('Как в настройках')
    await user.selectOptions(mode, 'own')
    await user.selectOptions(within(box).getByRole('combobox', { name: 'Тон' }), 'supportive')
    await user.selectOptions(within(box).getByRole('combobox', { name: 'Частота' }), 'weekly')
    await user.click(within(box).getByRole('checkbox', { name: 'Telegram' }))
    await user.click(within(box).getByRole('button', { name: 'Сохранить' }))
    await waitFor(() =>
      expect(called(fake, 'set_goal_nudges')[0]).toEqual({
        id: 'g-run',
        nudges: { tone: 'supportive', frequency: 'weekly', channels: ['app', 'brief', 'telegram'] },
      }),
    )
    await user.selectOptions(mode, 'settings')
    await waitFor(() => expect(called(fake, 'set_goal_nudges')[1]).toEqual({ id: 'g-run', nudges: {} }))
    await waitFor(() => expect(mode).toHaveDisplayValue('Как в настройках'))
  })
})

describe('settings sections', () => {
  it('nudge_settings write only their keys; the tone example follows the tone', async () => {
    const { fake } = renderApp({}, { hash: '#/settings' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Цели и напоминания' }))
    const tone = await screen.findByRole('group', { name: 'Тон' })
    await user.click(within(tone).getByRole('button', { name: 'Мягкий' }))
    await waitFor(() => expect(called(fake, 'set_setting')[0]).toEqual({ key: 'nudges.tone', value: 'supportive' }))
    expect(within(tone).getByRole('button', { name: 'Мягкий' })).toHaveAttribute('aria-pressed', 'true')
    expect(screen.getByTestId('tone-example')).toHaveTextContent('Без спешки')
    await user.selectOptions(screen.getByRole('combobox', { name: 'Частота' }), 'daily')
    const from = screen.getByLabelText('Тихие часы: с')
    await user.clear(from)
    await user.type(from, '22:30{Enter}')
    const limit = screen.getByRole('spinbutton', { name: 'Не больше в день' })
    await user.clear(limit)
    await user.type(limit, '5{Enter}')
    const days = screen.getByRole('group', { name: 'Тихие дни' })
    await user.click(within(days).getByRole('button', { name: 'Сб' }))
    await user.click(screen.getByRole('checkbox', { name: 'Telegram' }))
    await waitFor(() =>
      expect(called(fake, 'set_setting')).toEqual(
        expect.arrayContaining([
          { key: 'nudges.stalled_frequency', value: 'daily' },
          { key: 'nudges.quiet_hours.from', value: '22:30' },
          { key: 'nudges.daily_limit', value: 5 },
          { key: 'nudges.quiet_days', value: ['sun'] },
          { key: 'nudges.channels', value: ['app', 'brief', 'telegram'] },
        ]),
      ),
    )
    expect((fake.settings.values.nudges as { quiet_hours: { from: string } }).quiet_hours.from).toBe('22:30')
    // the reminder list lives here too
    expect(screen.getByTestId('reminders')).toBeInTheDocument()
  })

  it('review_schedule_settings: brief time and review day and time with the module on', async () => {
    const { fake } = renderApp({ productivity: true }, { hash: '#/settings' })
    const user = userEvent.setup()
    await user.click(await screen.findByRole('button', { name: 'Модули' }))
    const schedule = await screen.findByTestId('schedule')
    await user.selectOptions(within(schedule).getByRole('combobox', { name: 'День обзора' }), 'fri')
    const time = within(schedule).getByLabelText('Время обзора')
    await user.clear(time)
    await user.type(time, '17:00{Enter}')
    await waitFor(() =>
      expect(called(fake, 'set_setting')).toEqual(
        expect.arrayContaining([
          { key: 'modules.productivity.review_day', value: 'fri' },
          { key: 'modules.productivity.review_time', value: '17:00' },
        ]),
      ),
    )
  })

  it('language, Telegram pairing link, backup and MCP', async () => {
    const { fake } = renderApp({}, { hash: '#/settings' })
    const user = userEvent.setup()
    await user.selectOptions(await screen.findByRole('combobox', { name: 'Язык' }), 'en')
    await waitFor(() => expect(called(fake, 'set_setting')[0]).toEqual({ key: 'ui.language', value: 'en' }))

    await user.click(screen.getByRole('button', { name: 'Ключи и Telegram' }))
    // a token and no owner: the pairing link at once
    expect(await screen.findByTestId('tg-pairing')).toHaveTextContent('t.me/little_helper_bot?start=K7Q29F')

    await user.click(screen.getByRole('button', { name: 'Память и бэкап' }))
    expect(await screen.findByText(/memory: 3 facts/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Сделать копию сейчас' }))
    await waitFor(() => expect(called(fake, 'backup_now')).toHaveLength(1))
    await user.click(screen.getByRole('switch', { name: 'Бэкап памяти в git' }))
    await waitFor(() => expect(called(fake, 'set_setting')).toContainEqual({ key: 'backup.enabled', value: false }))

    await user.click(screen.getByRole('button', { name: 'MCP' }))
    await user.click(await screen.findByRole('switch', { name: 'Разрешить предлагать факты' }))
    await waitFor(() => expect(called(fake, 'set_setting')).toContainEqual({ key: 'mcp.allow_propose', value: true }))
  })
})
