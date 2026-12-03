// Changes add-onboarding-wizard and add-settings-secrets-telegram against the fake app bridge:
// the first-run wizard, re-running it, Settings → «Ключи и Telegram» and «Служба и обновления».
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { called, renderApp } from '@/test-utils'

const next = () => screen.getByRole('button', { name: 'Дальше' })

describe('first-run wizard', () => {
  it('First run without the service: install after the Keychain explanation, sign in, model, modules, calendar, first request', async () => {
    const user = userEvent.setup()
    const { fake } = renderApp({ firstRun: true, running: false, defaultModel: null })
    const wizard = await screen.findByTestId('wizard')
    expect(within(wizard).getByRole('heading', { level: 2, name: 'Установим помощника' })).toBeInTheDocument()
    // the explanation is on screen before anything is installed
    expect(wizard).toHaveTextContent('Сейчас macOS может показать окно про связку ключей')
    expect(wizard).toHaveTextContent('Разрешать всегда')
    expect(called(fake, 'install_service')).toHaveLength(0)
    await user.click(screen.getByRole('button', { name: 'Установить службу' }))
    expect(await screen.findByText('Служба работает · версия 0.3.0')).toBeInTheDocument()
    expect(called(fake, 'install_service')).toHaveLength(1)
    await user.click(next())

    // who answers: ChatGPT through the daemon
    expect(await screen.findByRole('heading', { level: 2, name: 'Кто будет отвечать?' })).toBeInTheDocument()
    expect(next()).toBeDisabled()
    await user.click(screen.getByRole('button', { name: 'Войти через ChatGPT' }))
    expect(await screen.findByText(/Открыл браузер/)).toBeInTheDocument()
    expect(await screen.findByText('Вы вошли: marina@example.com', {}, { timeout: 3000 })).toBeInTheDocument()
    expect(called(fake, 'chatgpt_login')).toHaveLength(1)
    await waitFor(() => expect(next()).toBeEnabled())
    await user.click(next())

    // model: the first usable one is chosen
    expect(await screen.findByRole('heading', { level: 2, name: 'Модель по умолчанию' })).toBeInTheDocument()
    await waitFor(() => expect(fake.settings.default_model).not.toBeNull())
    await waitFor(() => expect(next()).toBeEnabled())
    await user.click(next())

    // modules and the calendar (the macOS prompt is explained first)
    expect(await screen.findByRole('heading', { level: 2, name: 'Что включить' })).toBeInTheDocument()
    await user.click(await screen.findByRole('switch', { name: 'Дела и входящие' }))
    await waitFor(() => expect(called(fake, 'set_module')[0]).toEqual({ id: 'productivity', part: null, enabled: true }))
    await user.click(screen.getByRole('button', { name: 'Подключить' }))
    expect(screen.getByTestId('cal-explain')).toHaveTextContent('Разрешить')
    expect(called(fake, 'calendar_connect_eventkit')).toHaveLength(0)
    await user.click(screen.getByRole('button', { name: 'Продолжить' }))
    expect(await screen.findByText('подключён')).toBeInTheDocument()
    await user.click(next())

    // try: a first request opens the chat with it
    expect(await screen.findByRole('heading', { level: 2, name: 'Готово. Попробуйте' })).toBeInTheDocument()
    expect(screen.getByText('Календарь подключён')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: /Что у меня сегодня\?/ }))
    await waitFor(() => expect(screen.queryByTestId('wizard')).toBeNull())
    await waitFor(() => expect(called(fake, 'send_message')[0]).toMatchObject({ text: 'Что у меня сегодня?' }))
    expect(localStorage.getItem('lh.onboarding.done')).toBe('1')
  })

  it('API key instead of ChatGPT: the value goes to the daemon and is never shown', async () => {
    const user = userEvent.setup()
    const { fake } = renderApp({ firstRun: true, defaultModel: null })
    await screen.findByText(/Служба уже установлена/)
    await user.click(next())
    await user.click(await screen.findByRole('button', { name: /У меня есть ключ API/ }))
    await user.type(screen.getByLabelText('Ключ API'), 'sk-or-secret-value')
    await user.click(screen.getByRole('button', { name: 'Сохранить' }))
    expect(await screen.findByText('Ключ OpenRouter сохранён в связке ключей')).toBeInTheDocument()
    expect(called(fake, 'secret_set')[0]).toEqual({ account: 'openrouter', value: 'sk-or-secret-value' })
    expect(document.body.textContent).not.toContain('sk-or-secret-value')
    expect(next()).toBeEnabled()
  })

  it('not on later starts; re-run from Settings finds everything set up', async () => {
    const user = userEvent.setup()
    renderApp({}, { hash: '#/settings' })
    await screen.findByRole('navigation', { name: 'Разделы настроек' })
    expect(screen.queryByTestId('wizard')).toBeNull()
    await user.click(screen.getByRole('button', { name: 'Открыть мастер' }))
    expect(await screen.findByTestId('wizard')).toHaveTextContent('Служба уже установлена и работает')
    await user.click(screen.getByRole('button', { name: 'Пропустить настройку' }))
    await waitFor(() => expect(screen.queryByTestId('wizard')).toBeNull())
  })
})

describe('Settings → «Ключи и Telegram»', () => {
  it('Key set, replaced and removed from Settings', async () => {
    const user = userEvent.setup()
    const { fake } = renderApp({ secrets: ['anthropic'] }, { hash: '#/settings/keys' })
    const anthropic = await screen.findByTestId('key-anthropic')
    expect(anthropic).toHaveTextContent('задан · хранится в связке ключей')
    const or = screen.getByTestId('key-openrouter')
    expect(or).toHaveTextContent('не задан')
    await user.click(within(or).getByRole('button', { name: 'Добавить ключ: OpenRouter' }))
    await user.type(within(or).getByLabelText('Ключ OpenRouter'), 'sk-or-1{Enter}')
    await waitFor(() => expect(screen.getByTestId('key-openrouter')).toHaveTextContent('задан'))
    expect(fake.secrets.has('openrouter')).toBe(true)
    await user.click(within(screen.getByTestId('key-anthropic')).getByRole('button', { name: 'Удалить: Anthropic' }))
    await waitFor(() => expect(screen.getByTestId('key-anthropic')).toHaveTextContent('не задан'))
    expect(called(fake, 'secret_delete')[0]).toEqual({ account: 'anthropic' })
    expect(document.body.textContent).not.toContain('sk-or-1')
  })

  it('Telegram: token, pairing link and QR, paired, unpair', async () => {
    const user = userEvent.setup()
    const { fake } = renderApp({ telegram: { token_set: false, bot: null, polling: false } }, { hash: '#/settings/keys' })
    expect(await screen.findByTestId('tg-step')).toHaveTextContent('шаг 1 из 2')
    await user.type(screen.getByLabelText('Токен бота'), '123:AAbot')
    await user.click(screen.getByRole('button', { name: 'Сохранить' }))
    const pairing = await screen.findByTestId('tg-pairing')
    expect(called(fake, 'set_setting')).toContainEqual({ key: 'telegram.enabled', value: true })
    expect(await within(pairing).findByTestId('tg-link')).toHaveTextContent('t.me/little_helper_bot?start=K7Q29F')
    expect(within(pairing).getByRole('img', { name: /QR-код ссылки на бота @little_helper_bot/ }).querySelector('svg')).not.toBeNull()
    // the phone pressed «Запустить»
    Object.assign(fake.telegram, { paired: true, owner: { chat_id: 1, name: '@marina', paired_at: '2026-11-01T10:05:00+03:00' } })
    expect(await screen.findByText('Привязан: @marina', {}, { timeout: 4000 })).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Отвязать' }))
    await waitFor(() => expect(called(fake, 'telegram_unpair')).toHaveLength(1))
  })

  it('Service section: version and the update button when outdated', async () => {
    const user = userEvent.setup()
    renderApp({ missing: ['people'] }, { hash: '#/settings/service' })
    expect(await screen.findByTestId('svc-badge')).toHaveTextContent('есть обновление')
    const section = screen.getByRole('region', { name: 'Служба и обновления' })
    await user.click(within(section).getByRole('button', { name: 'Обновить службу' }))
    await user.click(await screen.findByRole('button', { name: 'Продолжить' }))
    await user.click(await screen.findByRole('button', { name: 'Готово' }))
    await waitFor(() => expect(screen.getByTestId('svc-badge')).toHaveTextContent('актуальна'))
  })
})
