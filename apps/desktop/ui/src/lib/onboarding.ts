// First run, the in-app service update and Settings → «Ключи и Telegram» (changes
// add-onboarding-wizard, add-in-app-service-update, add-settings-secrets-telegram): wire types
// of the app commands (src-tauri/src/core/onboarding.rs) and the state the wizard starts from.

import { invoke, type DaemonStatus, type ModelList, type SettingsView } from '@/lib/api'
import { tauri } from '@/lib/tauri'

export interface ServiceUpdated {
  changed: boolean
  from: string | null
  status: DaemonStatus
}

export interface ServiceInfo {
  installed: boolean
  state: 'running' | 'stopped' | 'not_loaded'
  pid: number | null
  program: string | null
  pinned: boolean
  app_version: string
  status: DaemonStatus
}

export interface ChatgptAccount {
  label: string
  email?: string
  plan_usage: boolean
  signed_in: boolean
  active: boolean
}

export interface ChatgptStatus {
  signed_in: boolean
  accounts: ChatgptAccount[]
  login: 'idle' | 'waiting' | 'done' | 'failed'
  url?: string
  error?: string
}

export interface SecretPresence {
  account: string
  present: boolean
  error?: string
}

export interface SecretList {
  secrets: SecretPresence[]
  store: string
}

export interface SecretWritten {
  account: string
  changed: boolean
  store: string
}

export interface TelegramLink {
  code: string
  expires_at: string
  bot_username: string | null
  link: string | null
  qr_svg: string | null
}

declare module '@/lib/api' {
  interface Commands {
    service_info: [undefined, ServiceInfo]
    chatgpt_status: [undefined, ChatgptStatus]
    chatgpt_login: [undefined, ChatgptStatus]
    secrets_presence: [{ accounts: string[] }, SecretList]
    secret_set: [{ account: string; value: string }, SecretWritten]
    secret_delete: [{ account: string }, SecretWritten]
    telegram_link: [undefined, TelegramLink]
    telegram_unpair: [undefined, boolean]
    calendar_connect_eventkit: [undefined, { account: { id: string; kind: string; name: string }; calendars: unknown[] }]
  }
}

/** Steps of `update_service`, in order. */
export const UPDATE_STEPS = ['copy', 'restart', 'check'] as const
export type UpdateStep = (typeof UPDATE_STEPS)[number]

/**
 * Update the service (as `lh service update`); `onStep` gets each step as it starts. Goes
 * through a Tauri channel, so it is not part of the plain `invoke` table.
 */
export async function updateService(onStep: (s: UpdateStep) => void): Promise<ServiceUpdated> {
  const T = tauri() as unknown as
    | { core: { invoke: (c: string, a?: Record<string, unknown>) => Promise<unknown>; Channel: new () => { onmessage: (s: string) => void } } }
    | undefined
  if (!T) throw { code: 'no_app', message: 'no app bridge' }
  const ch = new T.core.Channel()
  ch.onmessage = (s) => onStep(s as UpdateStep)
  return (await T.core.invoke('update_service', { onStep: ch })) as ServiceUpdated
}

/** Provider keys the app offers (lh-models presets that take a key; account = provider id). */
export const KEY_PROVIDERS: { id: string; name: string; short: string; placeholder: string }[] = [
  { id: 'openrouter', name: 'OpenRouter', short: 'OR', placeholder: 'sk-or-…' },
  { id: 'anthropic', name: 'Anthropic', short: 'A', placeholder: 'sk-ant-…' },
  { id: 'openai', name: 'OpenAI', short: 'AI', placeholder: 'sk-…' },
  { id: 'kimi', name: 'Kimi', short: 'K', placeholder: 'sk-…' },
]

/** The Telegram bot token's secret account (lhd telegram::ACCOUNT). */
export const TELEGRAM_ACCOUNT = 'telegram'

/** «Готово» flag of the wizard on this Mac (re-run from Settings or ⌘K). */
const DONE_KEY = 'lh.onboarding.done'

export const onboardingDone = (): boolean => {
  try {
    return localStorage.getItem(DONE_KEY) === '1'
  } catch {
    return true
  }
}

export const setOnboardingDone = (done: boolean) => {
  try {
    if (done) localStorage.setItem(DONE_KEY, '1')
    else localStorage.removeItem(DONE_KEY)
  } catch {
    // private mode: the wizard just shows again
  }
}

/** A provider answers: a key is stored, the ChatGPT account is signed in, or it runs locally. */
export const usableProviders = (m: ModelList | null): string[] =>
  (m?.providers ?? []).filter((p) => p.key === 'ok' || p.key === 'signed_in').map((p) => p.id)

/**
 * Whether the app should open the wizard by itself: never after «Готово»/«Пропустить»; else
 * when the service is not running or nothing can answer yet (no default model).
 */
export function needsOnboarding(status: DaemonStatus | null, settings: SettingsView | null): boolean {
  if (onboardingDone()) return false
  if (!status?.running) return true
  return !settings?.default_model
}

/** Poll the ChatGPT sign-in until it leaves `waiting` (or `stop` returns true). */
export async function waitSignIn(stop: () => boolean, everyMs = 1500): Promise<ChatgptStatus | null> {
  for (;;) {
    if (stop()) return null
    const s = await invoke('chatgpt_status')
    if (s.login !== 'waiting') return s
    await new Promise((r) => setTimeout(r, everyMs))
  }
}
