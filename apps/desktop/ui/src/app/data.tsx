import { createContext, use, type Dispatch, type SetStateAction } from 'react'
import type { ModelList, SettingsView, Thread } from '@/lib/api'

// What the shell shares with its pages: the thread list, the review-queue count (sidebar
// badge), models and settings, the chat banner and error handling.

export interface Banner {
  text: string
  warn: boolean
}

export interface AppData {
  threads: Thread[] | null
  refreshThreads(): Promise<void>
  /** Pending memory candidates (sidebar badge). */
  pending: number
  setPending(n: number): void
  refreshPending(): Promise<void>
  /** Items in the Inbox (null: the productivity module is off or the count is unknown). */
  inbox: number | null
  refreshInbox(): Promise<void>
  models: ModelList | null
  settings: SettingsView
  setSettings(s: SettingsView): void
  reloadModels(): Promise<void>
  banner: Banner | null
  setBanner: Dispatch<SetStateAction<Banner | null>>
  /** A command failed: the service screen for `not_running`, else the chat banner. */
  fail(e: unknown): void
  openModelChoice(): void
}

export const DataContext = createContext<AppData | null>(null)

export function useData(): AppData {
  const d = use(DataContext)
  if (!d) throw new Error('useData outside the shell')
  return d
}

export const isNotRunning = (e: unknown) => !!e && typeof e === 'object' && (e as { code?: string }).code === 'not_running'
