// Reading aloud (change add-tts): one shared view of the daemon's speaker for the «Озвучить»
// buttons, `/say`, the bar above the composer and Settings. The daemon plays the sound; the
// app starts, pauses and stops it and polls the status while a reading runs.

import { useSyncExternalStore } from 'react'
import { invoke, type SpeechStatus } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { toast } from '@/components/ui/toast'

export const IDLE: SpeechStatus = { state: 'idle', source: null, paragraph: 0, paragraphs: 0, progress: 0 }

/** How often the status is asked while something is read. */
export const POLL_MS = 300

let status: SpeechStatus = IDLE
let timer: ReturnType<typeof setTimeout> | null = null
const listeners = new Set<() => void>()

function set(s: SpeechStatus) {
  status = s
  listeners.forEach((l) => l())
  if (s.state !== 'idle') schedule()
}

function schedule() {
  if (timer) return
  timer = setTimeout(() => {
    timer = null
    invoke('speech_status')
      .then(set)
      .catch(() => set(IDLE))
  }, POLL_MS)
}

function fail(e: unknown) {
  toast({ title: commandError(e), variant: 'danger' })
}

/** Message source key for a chat message. */
export const messageSource = (key: string | number) => `msg:${key}`

export function active(s: SpeechStatus): boolean {
  return s.state !== 'idle'
}

/** Start reading `text` (with `voice` for this reading only); errors (no voice, nothing to read) become a toast. */
export async function speak(text: string, source: string, voice?: string): Promise<boolean> {
  try {
    set(await invoke('speech_speak', voice ? { text, source, voice } : { text, source }))
    return true
  } catch (e) {
    fail(e)
    return false
  }
}

export async function control(action: 'pause' | 'resume' | 'stop'): Promise<void> {
  try {
    set(await invoke('speech_control', { action }))
  } catch (e) {
    fail(e)
  }
}

/** Stop before a new message is sent (the daemon stops too; this updates the buttons now). */
export function stopForNewMessage(): void {
  if (active(status)) void control('stop')
}

export function useSpeech(): SpeechStatus {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l)
      return () => listeners.delete(l)
    },
    () => status,
  )
}

/** Tests: forget the shared status between renders. */
export function resetSpeech(): void {
  if (timer) clearTimeout(timer)
  timer = null
  status = IDLE
}
