// Spec: desktop-people (add-people-v0) — the «Люди» list, person page, merge and split,
// capture review and notes/interactions against the fake app bridge.
import { act, fireEvent, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'
import { PEOPLE, PROPOSALS } from '@/testing/people-fixtures'
import { sortPeople, whenFields, type PersonSummary } from '@/lib/people'

const nav = () => screen.getByRole('navigation', { name: 'Little Helper' })
const rows = () => screen.findAllByTestId('person-row')
const names = async () => (await rows()).map((r) => r.querySelector('.font-medium')?.textContent)
const list = (hash = '#/people', extra = {}) => renderApp({ people: PEOPLE, ...extra }, { hash })

/** The person page's «…» menu (people-ux-p1). */
async function menu(user: ReturnType<typeof userEvent.setup>, item: string) {
  await user.click(screen.getByRole('button', { name: 'Ещё' }))
  await user.click(await screen.findByRole('menuitem', { name: item }))
}

describe('People screen', () => {
  it('People list: last contact, waiting, next meeting, private lock; sort and search', async () => {
    const { fake } = list()
    const user = userEvent.setup()
    // nav-v2: «Люди» is a tab of Memory
    expect(await screen.findByRole('tab', { name: 'Люди', selected: true })).toBeInTheDocument()
    // persons only by default (fix-acceptance-2026-12-03); «давно не говорил»: never contacted first
    expect(await names()).toEqual(['Иван Сидоров', 'Иван Петров', 'Иван П.', 'Анна Смирнова'])
    const [sid, ivan, ivanp, anna] = await rows()
    expect(sid).toHaveTextContent('контактов не было')
    expect(within(sid).getByRole('img', { name: 'Личное: только локальные модели' })).toBeInTheDocument()
    expect(within(anna).queryByRole('img')).toBeNull()
    expect(ivan).toHaveTextContent('Ваня')
    expect(ivan).toHaveTextContent('последний контакт 14 дней назад')
    expect(ivan).toHaveTextContent('ждёте: 1')
    expect(ivan).toHaveTextContent('встреча сб, 5 дек., 10:00')
    expect(ivanp).toHaveTextContent('последний контакт 3 дня назад')
    expect(anna).toHaveTextContent('последний контакт вчера')
    expect(called(fake, 'people_list')[0]).toEqual({ kind: 'person' })
    // organizations and topics are behind the filter, without «контактов не было»
    await user.selectOptions(screen.getByRole('combobox', { name: 'Кто' }), 'all')
    await waitFor(async () => expect(await names()).toEqual(['Иван Сидоров', 'Студия «Север»', 'Иван Петров', 'Иван П.', 'Анна Смирнова']))
    const north = (await rows())[1]
    expect(north).toHaveTextContent('организация')
    expect(north).not.toHaveTextContent('контактов не было')
    // «по алфавиту»
    await user.selectOptions(screen.getByRole('combobox', { name: 'Сортировка' }), 'name')
    expect(await names()).toEqual(['Анна Смирнова', 'Иван П.', 'Иван Петров', 'Иван Сидоров', 'Студия «Север»'])
    // search by another name goes to the daemon
    await user.type(screen.getByRole('searchbox', { name: 'Поиск по людям' }), 'ваня')
    await waitFor(async () => expect(await names()).toEqual(['Иван Петров']))
    expect(called(fake, 'people_list').at(-1)).toEqual({ kind: 'all', q: 'ваня' })
    await user.clear(screen.getByRole('searchbox', { name: 'Поиск по людям' }))
    await user.selectOptions(screen.getByRole('combobox', { name: 'Кто' }), 'org')
    await waitFor(async () => expect(await names()).toEqual(['Студия «Север»']))
    await user.type(screen.getByRole('searchbox', { name: 'Поиск по людям' }), 'никто')
    expect(await screen.findByText('Никого не нашлось.')).toBeInTheDocument()
  })

  it('sort helper: ties by name, never contacted first', () => {
    const p = (name: string, d?: number): PersonSummary => ({ id: name, kind: 'person', name, aliases: [], private: false, contact_count: 0, open_waiting: 0, ...(d != null ? { days_since_contact: d, last_contact: '2026-12-01' } : {}) })
    expect(sortPeople([p('Б', 2), p('А', 2), p('В'), p('Г', 9)], 'stale').map((x) => x.name)).toEqual(['В', 'Г', 'А', 'Б'])
    expect(whenFields('')).toEqual({})
    expect(whenFields('2026-12-01')).toEqual({ date: '2026-12-01' })
    expect(whenFields(' вчера ')).toEqual({ when: 'вчера' })
  })

  it('empty state explains the screen', async () => {
    renderApp({}, { hash: '#/people' })
    expect(await screen.findByText(/Здесь пока никого/)).toBeInTheDocument()
  })

  it('is a tab of Memory (nav-v2) and in ⌘K', async () => {
    renderApp({ people: PEOPLE })
    const user = userEvent.setup()
    await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.keyboard('{Meta>}k{/Meta}')
    await user.type(within(await screen.findByRole('dialog')).getByRole('combobox'), 'люди')
    await user.click(screen.getByRole('option', { name: /^Люди/ }))
    expect(await screen.findByRole('tab', { name: 'Люди', selected: true })).toBeInTheDocument()
    expect(within(nav()).getByRole('link', { name: 'Память' })).toHaveAttribute('aria-current', 'page')
    expect(within(nav()).queryByRole('link', { name: 'Люди' })).toBeNull()
  })

  it('Add person: name, other names and emails, then the person page', async () => {
    const { fake } = list()
    const user = userEvent.setup()
    await rows()
    await user.click(screen.getByRole('button', { name: 'Добавить человека' }))
    const dialog = await screen.findByRole('dialog')
    expect(within(dialog).getByRole('button', { name: 'Добавить' })).toBeDisabled()
    await user.type(within(dialog).getByRole('textbox', { name: 'Имя' }), 'Олег Смирнов')
    await user.type(within(dialog).getByRole('textbox', { name: 'Другие имена' }), 'Олег, Олежка')
    await user.type(within(dialog).getByRole('textbox', { name: 'Почта' }), 'oleg@example.com')
    await user.click(within(dialog).getByRole('button', { name: 'Добавить' }))
    expect(await screen.findByRole('heading', { name: /Олег Смирнов/, level: 1 })).toBeInTheDocument()
    expect(called(fake, 'person_create')[0]).toEqual({ request: { name: 'Олег Смирнов', kind: 'person', aliases: ['Олег', 'Олежка'], emails: ['oleg@example.com'] } })
    expect(screen.getByTestId('person-stats')).toHaveTextContent('контактов не было')
    expect(screen.getByRole('img', { name: 'Личное: только локальные модели' })).toBeInTheDocument()
  })

  it('Person page: header, facts with sources, timeline, waiting, meetings; private toggle and names', async () => {
    const { fake } = list('#/people/p-ivan')
    const user = userEvent.setup()
    expect(await screen.findByRole('heading', { name: /Иван Петров/, level: 1 })).toBeInTheDocument()
    expect(screen.getByTestId('person-stats')).toHaveTextContent('последний контакт 14 дней назад')
    expect(screen.getByTestId('person-stats')).toHaveTextContent('1 контакт')
    const facts = screen.getAllByTestId('person-fact')
    expect(within(facts[0]).getByRole('link', { name: 'из разговора' })).toHaveAttribute('href', '#/chat/th-1/4')
    expect(facts[1]).toHaveTextContent('вручную')
    const [meeting] = screen.getAllByTestId('interaction')
    expect(meeting).toHaveTextContent('встреча')
    expect(meeting).toHaveTextContent('19 ноября 2026')
    expect(meeting).toHaveTextContent('Обсудили сайт')
    expect(screen.getByTestId('person-waiting')).toHaveTextContent('Макет от Ивана')
    expect(screen.getByTestId('person-meeting')).toHaveTextContent('Созвон с Иваном')
    // how meetings are matched (fix-acceptance-2026-12-03)
    expect(screen.getByTestId('meeting-match-hint')).toHaveTextContent('ivan@example.com')
    // read first: editing is behind «…» → «Изменить» (people-ux-p1)
    expect(screen.queryByRole('switch', { name: 'Личное: только локальные модели' })).toBeNull()
    expect(screen.queryByRole('textbox', { name: 'Новое имя' })).toBeNull()
    await menu(user, 'Изменить')
    // private toggle
    const sw = screen.getByRole('switch', { name: 'Личное: только локальные модели' })
    expect(sw).toBeChecked()
    await user.click(sw)
    await waitFor(() => expect(screen.getByRole('switch', { name: 'Личное: только локальные модели' })).not.toBeChecked())
    expect(called(fake, 'person_update').at(-1)).toEqual({ id: 'p-ivan', patch: { private: false } })
    expect(screen.queryByRole('img', { name: 'Личное: только локальные модели' })).toBeNull()
    // names and emails
    await user.type(screen.getByRole('textbox', { name: 'Новое имя' }), 'Иван Сергеевич{Enter}')
    await waitFor(() => expect(screen.getByRole('list', { name: 'Новое имя' })).toHaveTextContent('Иван Сергеевич'))
    expect(called(fake, 'person_aliases').at(-1)).toEqual({ id: 'p-ivan', change: { add: ['Иван Сергеевич'] } })
    await user.click(screen.getByRole('button', { name: 'Удалить имя: Ваня' }))
    await waitFor(() => expect(screen.getByRole('list', { name: 'Новое имя' })).not.toHaveTextContent('Ваня'))
    await user.type(screen.getByRole('textbox', { name: 'Новая почта' }), 'плохо')
    await user.click(screen.getByRole('button', { name: 'Добавить почту' }))
    expect(await screen.findByText(/invalid email/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Удалить почту: ivan@example.com' }))
    expect(await screen.findByText('Почты нет.')).toBeInTheDocument()
    expect(screen.getByTestId('meeting-match-hint')).toHaveTextContent('Почты нет — встречи из календаря засчитываются, только если участник записан именем «Иван Петров»')
  })

  it('a person page opens by name; a name that matches several people says so', async () => {
    const { unmount } = list('#/people/Иван Петров')
    expect(await screen.findByRole('heading', { name: /Иван Петров/, level: 1 })).toBeInTheDocument()
    unmount()
    renderApp({ people: [{ id: 'm1', name: 'Маша' }, { id: 'm2', name: 'Маша' }] }, { hash: '#/people/Маша' })
    expect(await screen.findByRole('alert')).toHaveTextContent('matches several people')
  })

  it('Merge and split', async () => {
    const { fake } = list('#/people/p-ivan')
    const user = userEvent.setup()
    await screen.findByRole('heading', { name: /Иван Петров/, level: 1 })
    await menu(user, 'Объединить с…')
    const dialog = await screen.findByRole('dialog')
    expect(within(dialog).queryByRole('button', { name: 'Объединить: Иван Петров' })).toBeNull()
    await user.type(within(dialog).getByRole('searchbox', { name: 'Найти запись' }), 'ivanp')
    await user.click(await within(dialog).findByRole('button', { name: 'Объединить: Иван П.' }))
    await waitFor(() => expect(screen.getByTestId('merged-entity')).toHaveTextContent('Иван П.'))
    expect(called(fake, 'person_merge')[0]).toEqual({ id: 'p-ivan', from: 'p-ivanp' })
    // the merged entity's names and contacts come along
    expect(screen.getByRole('list', { name: 'Новое имя' })).toHaveTextContent('@ivanp')
    expect(screen.getByTestId('person-stats')).toHaveTextContent('последний контакт 3 дня назад')
    expect(screen.getByTestId('person-stats')).toHaveTextContent('2 контакта')
    expect(screen.getAllByTestId('interaction')[0]).toHaveTextContent('сообщение')
    expect(screen.getAllByTestId('interaction')[0]).toHaveTextContent('Telegram')
    // split undoes it
    await user.click(screen.getByRole('button', { name: 'Разделить: Иван П.' }))
    await waitFor(() => expect(screen.queryByTestId('merged-entity')).toBeNull())
    expect(called(fake, 'person_split')[0]).toEqual({ id: 'p-ivanp' })
    expect(screen.getByTestId('person-stats')).toHaveTextContent('1 контакт')
    expect(await screen.findByText('Отделено: Иван П.')).toBeInTheDocument()
  })

  // desktop-people "Delete a person with undo" (change people-delete)
  it('Delete a person with undo', async () => {
    const { fake } = list('#/people/p-ivan')
    const user = userEvent.setup()
    await screen.findByRole('heading', { name: /Иван Петров/, level: 1 })
    await menu(user, 'Удалить')
    const dialog = await screen.findByRole('dialog', { name: 'Удалить «Иван Петров»?' })
    expect(dialog).toHaveTextContent('факты о нём сотрутся')
    expect(dialog).toHaveTextContent('в течение 7 дней')
    // cancel leaves everything
    await user.click(within(dialog).getByRole('button', { name: 'Отмена' }))
    expect(called(fake, 'person_delete')).toEqual([])
    await menu(user, 'Удалить')
    await user.click(within(await screen.findByRole('dialog')).getByRole('button', { name: 'Удалить' }))
    await waitFor(() => expect(window.location.hash).toBe('#/people'))
    expect(called(fake, 'person_delete')).toEqual([{ id: 'p-ivan' }])
    expect(await screen.findByText('Удалён: Иван Петров')).toBeInTheDocument()
    expect(await names()).not.toContain('Иван Петров')
    await user.click(screen.getByRole('button', { name: 'Отменить' }))
    expect(await screen.findByRole('heading', { name: /Иван Петров/, level: 1 })).toBeInTheDocument()
    expect(called(fake, 'person_restore')).toEqual([{ id: 'p-ivan' }])
  }, 15_000)

  it('Capture review: an ambiguous name needs a choice; edits go with accept', async () => {
    const { fake } = list('#/people', { peopleProposals: PROPOSALS })
    const user = userEvent.setup()
    // proposals wait behind one banner (people-ux-p1)
    const banner = await screen.findByTestId('people-banner')
    expect(banner).toHaveTextContent('Предложено записать: 1 встреча или разговор')
    expect(screen.queryByTestId('people-proposal')).toBeNull()
    await user.click(within(banner).getByRole('button', { name: 'Разобрать' }))
    const card = await screen.findByTestId('people-proposal')
    expect(card).toHaveTextContent('Вчера встретил Ивана, он ищет дизайнера')
    expect(card).toHaveTextContent('несколько совпадений')
    expect(within(card).getByRole('textbox', { name: 'Факт о Иван' })).toHaveValue('Ищет дизайнера')
    // no choice yet
    await user.click(within(card).getByRole('button', { name: 'Принять' }))
    expect(await within(card).findByRole('alert')).toHaveTextContent('Выберите, о ком речь')
    expect(called(fake, 'people_proposal_accept')).toHaveLength(0)
    await user.selectOptions(within(card).getByRole('combobox', { name: 'Кто такой «Иван»' }), 'p-ivan')
    await user.selectOptions(within(card).getByRole('combobox', { name: 'Вид' }), 'conversation')
    fireEvent.change(within(card).getByLabelText('Дата'), { target: { value: '2026-12-01' } })
    const fact = within(card).getByRole('textbox', { name: 'Факт о Иван Петров' })
    await user.clear(fact)
    await user.type(fact, 'Ищет дизайнера интерфейсов')
    await user.click(within(card).getByRole('button', { name: 'Принять' }))
    await waitFor(() => expect(screen.queryByTestId('people-proposal')).toBeNull())
    expect(called(fake, 'people_proposal_accept')[0]).toEqual({
      id: 'pp-1',
      request: {
        people: [{ id: 'p-ivan', name: 'Иван Петров' }],
        kind: 'conversation',
        date: '2026-12-01',
        facts: [{ person: 0, text: 'Ищет дизайнера интерфейсов' }],
      },
    })
    // the list reloaded: Иван's last contact is now 2 days ago
    await waitFor(async () => expect((await rows()).find((r) => r.textContent?.includes('Иван Петров'))).toHaveTextContent('последний контакт 2 дня назад'))
    await act(async () => {
      window.location.hash = '#/people/p-ivan'
    })
    expect(await screen.findByText('Ищет дизайнера интерфейсов')).toBeInTheDocument()
  })

  it('«Записать встречу»: the phrase becomes a proposal; a new person; reject', async () => {
    const { fake } = list()
    const user = userEvent.setup()
    await rows()
    await user.click(screen.getByRole('button', { name: 'Записать встречу или разговор' }))
    await user.type(screen.getByRole('textbox', { name: 'Что было' }), 'Вчера встретил Олега, он ищет работу')
    await user.click(screen.getByRole('button', { name: 'Разобрать' }))
    const card = await screen.findByTestId('people-proposal')
    expect(called(fake, 'people_capture')[0]).toEqual({ text: 'Вчера встретил Олега, он ищет работу' })
    expect(within(card).getByRole('combobox', { name: 'Кто такой «Олега»' })).toHaveDisplayValue('Новый человек: Олега')
    expect(within(card).getByLabelText('Дата')).toHaveValue('2026-12-02')
    expect(within(card).getByRole('combobox', { name: 'Вид' })).toHaveValue('meeting')
    await user.click(within(card).getByRole('button', { name: 'Отклонить' }))
    await waitFor(() => expect(screen.queryByTestId('people-proposal')).toBeNull())
    expect(called(fake, 'people_proposal_reject')).toEqual([{ id: expect.stringMatching(/^pp-/) }])
    // accept a new person
    await user.type(screen.getByRole('textbox', { name: 'Что было' }), 'Созвонился с Мартой')
    await user.click(screen.getByRole('button', { name: 'Разобрать' }))
    const c2 = await screen.findByTestId('people-proposal')
    await user.click(within(c2).getByRole('button', { name: 'Принять' }))
    await waitFor(async () => expect(await names()).toContain('Мартой'))
    expect(called(fake, 'people_proposal_accept')[0]).toMatchObject({ request: { people: [{ name: 'Мартой' }] } })
  })

  it('Add note and interaction; delete an interaction', async () => {
    const { fake } = list('#/people/p-anna')
    const user = userEvent.setup()
    await screen.findByRole('heading', { name: 'Анна Смирнова', level: 1 })
    expect(screen.getByText('Фактов пока нет.')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: '+ Факт' }))
    await user.type(screen.getByRole('textbox', { name: 'Заметка о человеке' }), 'Любит горы')
    await user.click(screen.getByRole('button', { name: 'Добавить заметку' }))
    expect(await screen.findByTestId('person-fact')).toHaveTextContent('Любит горы')
    expect(screen.getByTestId('person-fact')).toHaveTextContent('вручную')
    expect(called(fake, 'person_note')[0]).toEqual({ id: 'p-anna', note: { text: 'Любит горы' } })
    // «Это дубль» forgets the fact (fix-acceptance-2026-12-03), in the edit mode
    await user.click(screen.getByRole('button', { name: '+ Факт' }))
    await user.type(screen.getByRole('textbox', { name: 'Заметка о человеке' }), 'Любит горы!')
    await user.click(screen.getByRole('button', { name: 'Добавить заметку' }))
    await waitFor(() => expect(screen.getAllByTestId('person-fact')).toHaveLength(2))
    await menu(user, 'Изменить')
    await user.click(screen.getByRole('button', { name: 'Это дубль, забыть: Любит горы!' }))
    await waitFor(() => expect(screen.getAllByTestId('person-fact')).toHaveLength(1))
    expect(called(fake, 'memory_forget')[0]).toEqual({ id: expect.any(String) })
    // the chat source of an interaction links to the thread
    expect(within(screen.getByTestId('interaction')).getByRole('link', { name: 'из разговора' })).toHaveAttribute('href', '#/chat/th-2/7')
    // a phrase date
    await user.click(screen.getByRole('button', { name: 'Записать встречу или разговор' }))
    const form = screen.getByRole('form', { name: 'Записать встречу или разговор' })
    await user.selectOptions(within(form).getByRole('combobox', { name: 'Вид' }), 'meeting')
    await user.type(within(form).getByRole('textbox', { name: 'Когда' }), 'позавчера')
    await user.type(within(form).getByRole('textbox', { name: 'Заметка' }), 'Кофе')
    await user.click(within(form).getByRole('button', { name: 'Записать встречу или разговор' }))
    await waitFor(() => expect(screen.getAllByTestId('interaction')).toHaveLength(2))
    expect(called(fake, 'interaction_add')[0]).toEqual({ request: { kind: 'meeting', when: 'позавчера', note: 'Кофе', people: ['p-anna'] } })
    expect(screen.getAllByTestId('interaction')[1]).toHaveTextContent('1 декабря 2026')
    expect(screen.getByTestId('person-stats')).toHaveTextContent('2 контакта')
    // the form closes after a record; a phrase the daemon does not understand keeps it open
    expect(screen.queryByRole('form', { name: 'Записать встречу или разговор' })).toBeNull()
    await user.click(screen.getByRole('button', { name: 'Записать встречу или разговор' }))
    const form2 = screen.getByRole('form', { name: 'Записать встречу или разговор' })
    await user.type(within(form2).getByRole('textbox', { name: 'Когда' }), 'когда-нибудь')
    await user.click(within(form2).getByRole('button', { name: 'Записать встречу или разговор' }))
    expect(await screen.findByText(/cannot understand the date/)).toBeInTheDocument()
    expect(screen.getByRole('form', { name: 'Записать встречу или разговор' })).toBeInTheDocument()
    // delete
    await user.click(screen.getByRole('button', { name: 'Удалить запись от 1 декабря 2026 г.' }))
    await waitFor(() => expect(screen.getAllByTestId('interaction')).toHaveLength(1))
    expect(called(fake, 'interaction_delete')[0]).toEqual({ id: expect.stringMatching(/^int-/) })
  })

  it('Live updates: people-changed reloads the list and the person page', async () => {
    const { fake } = list()
    await rows()
    const ivan = fake.people.get('p-ivan') as { name: string }
    ivan.name = 'Иван Петрович'
    act(() => fake.emit('people-changed', 2))
    await waitFor(async () => expect(await names()).toContain('Иван Петрович'))
    await act(async () => {
      window.location.hash = '#/people/p-ivan'
    })
    await screen.findByRole('heading', { name: /Иван Петрович/, level: 1 })
    ivan.name = 'Иван П. Петров'
    act(() => fake.emit('people-changed', 3))
    expect(await screen.findByRole('heading', { name: /Иван П\. Петров/, level: 1 })).toBeInTheDocument()
  })

  it('composer @ picker: the «Люди» group, private persons locked for a cloud model, person refs', async () => {
    const { fake } = renderApp({ people: PEOPLE })
    const user = userEvent.setup()
    const box = await screen.findByRole('combobox', { name: 'Сообщение' })
    await user.type(box, 'что с @ива')
    const menu = await screen.findByRole('listbox', { name: 'Подсказки' })
    const groups = within(menu)
      .getAllByRole('group')
      .map((g) => within(g).getAllByRole('presentation')[0].textContent)
    expect(groups).toContain('Люди')
    const locked = within(menu).getByRole('option', { name: /Иван Петров/ })
    expect(locked).toHaveAttribute('aria-disabled', 'true')
    expect(locked).toHaveAttribute('title', 'Личный человек: отправляется только локальной модели')
    await user.clear(box)
    await user.type(box, '@анна')
    await user.click(await screen.findByRole('option', { name: /Анна Смирнова/ }))
    await user.type(box, 'привет{Enter}')
    await waitFor(() => expect(called(fake, 'send_message')).toHaveLength(1))
    expect(called(fake, 'send_message')[0]).toMatchObject({ contextRefs: [{ kind: 'person', id: 'p-anna' }] })
  })

  it('an older service shows the update hint instead of the screen', async () => {
    renderApp({ people: PEOPLE, missing: ['people'] }, { hash: '#/people' })
    expect((await screen.findAllByRole('button', { name: 'Обновить службу' })).length).toBeGreaterThan(0)
    expect(screen.queryByRole('button', { name: 'Добавить человека' })).toBeNull()
  })
})
