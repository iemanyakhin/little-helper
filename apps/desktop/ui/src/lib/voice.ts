// Voice input (change add-voice-input): record in the webview, recognize in the daemon
// (`stt_transcribe` → `POST /v1/stt`, whisper.cpp on this Mac), put the text into the field.
// The user sends it. Tests install a fake recorder as `window.__LH_FAKE_RECORDER__`.

import { invoke } from '@/lib/api'

export interface SttRoute {
  model?: string | null
  class?: string | null
  notice?: string | null
}

export interface SttResult {
  text: string
  language: string
  duration_ms: number
  elapsed_ms: number
  engine: string
  model: string
  route: SttRoute
}

export interface SttModelStatus {
  model: string
  /** `missing`, `downloading`, `ready` or `failed`. */
  state: string
  downloaded: number
  total: number
  error?: string | null
  loaded: boolean
  dir: string
  models: { id: string; bytes: number; ready: boolean }[]
}

declare module '@/lib/api' {
  interface Commands {
    stt_transcribe: [{ audio: string; mime: string; language?: string | null; workspaceId?: string | null }, SttResult]
    stt_model_status: [undefined, SttModelStatus]
    stt_model_download: [{ model?: string | null }, SttModelStatus]
  }
}

/** The bytes of a finished recording. */
export interface Recorded {
  audio: Uint8Array
  mime: string
}

/** A recording in progress. */
export interface Recording {
  /** Stop and return the audio. */
  stop(): Promise<Recorded>
  /** Stop and drop the audio. */
  cancel(): void
}

/** Starts recordings; `onLevel` gets the input level 0…1 several times a second. */
export interface Recorder {
  start(onLevel: (level: number) => void): Promise<Recording>
}

/** Set once the user has read the microphone explanation (before the macOS prompt). */
export const MIC_EXPLAINED_KEY = 'lh.voice.explained'

export function micExplained(): boolean {
  try {
    return localStorage.getItem(MIC_EXPLAINED_KEY) === '1'
  } catch {
    return false
  }
}

export function setMicExplained() {
  try {
    localStorage.setItem(MIC_EXPLAINED_KEY, '1')
  } catch {
    // no storage: the explanation shows again next time
  }
}

/**
 * The explanation screen shows only before the very first macOS prompt: not once the user
 * read it, and not when the microphone is already allowed (WebKit answers the Permissions API).
 */
export async function needsExplanation(): Promise<boolean> {
  if (micExplained()) return false
  try {
    const p = await navigator.permissions?.query({ name: 'microphone' as PermissionName })
    if (p?.state === 'granted') {
      setMicExplained()
      return false
    }
  } catch {
    // no Permissions API for the microphone: explain
  }
  return true
}

/** «Отправлять сразу» (`voice_input.auto_send`), read when the text arrives so a change applies at once. */
export async function autoSendEnabled(): Promise<boolean> {
  try {
    const s = await invoke('get_settings')
    const v = (s as { values?: { voice_input?: { auto_send?: boolean } } }).values?.voice_input
    return v?.auto_send === true
  } catch {
    return false
  }
}

/** Base64 of bytes (chunked: `String.fromCharCode` takes limited arguments). */
export function toBase64(b: Uint8Array): string {
  let s = ''
  for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode(...b.subarray(i, i + 0x8000))
  return btoa(s)
}

/** A 16-bit PCM mono WAV. */
export function wavBytes(samples: Float32Array, rate: number): Uint8Array {
  const out = new Uint8Array(44 + samples.length * 2)
  const v = new DataView(out.buffer)
  const str = (o: number, s: string) => [...s].forEach((c, i) => v.setUint8(o + i, c.charCodeAt(0)))
  str(0, 'RIFF')
  v.setUint32(4, 36 + samples.length * 2, true)
  str(8, 'WAVEfmt ')
  v.setUint32(16, 16, true)
  v.setUint16(20, 1, true)
  v.setUint16(22, 1, true)
  v.setUint32(24, rate, true)
  v.setUint32(28, rate * 2, true)
  v.setUint16(32, 2, true)
  v.setUint16(34, 16, true)
  str(36, 'data')
  v.setUint32(40, samples.length * 2, true)
  for (let i = 0; i < samples.length; i++) {
    const x = Math.max(-1, Math.min(1, samples[i]))
    v.setInt16(44 + i * 2, Math.round(x * 32767), true)
  }
  return out
}

/** RMS of a time-domain buffer, scaled so normal speech reaches ~0.6–1. */
export function levelOf(buf: Float32Array): number {
  let s = 0
  for (const x of buf) s += x * x
  return Math.min(1, Math.sqrt(s / Math.max(1, buf.length)) * 4)
}

/** The MediaRecorder type WebKit and Chromium both may support, best first. */
function pickMime(): string {
  const MR = window.MediaRecorder
  for (const m of ['audio/webm;codecs=opus', 'audio/mp4', 'audio/webm', 'audio/ogg;codecs=opus']) {
    if (MR?.isTypeSupported?.(m)) return m
  }
  return ''
}

/**
 * Decode the recording in the webview and resample to 16 kHz mono WAV (what Whisper wants);
 * when WebKit cannot decode its own format, the daemon gets the original (it reads WebM,
 * Ogg and MP4 too).
 */
async function toWav16k(blob: Blob): Promise<Recorded | null> {
  try {
    const Ctx = window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
    if (!Ctx || !window.OfflineAudioContext) return null
    const ctx = new Ctx()
    const decoded = await ctx.decodeAudioData(await blob.arrayBuffer())
    void ctx.close()
    const frames = Math.max(1, Math.ceil(decoded.duration * 16_000))
    const off = new OfflineAudioContext(1, frames, 16_000)
    const src = off.createBufferSource()
    src.buffer = decoded
    src.connect(off.destination)
    src.start()
    const out = await off.startRendering()
    return { audio: wavBytes(out.getChannelData(0), 16_000), mime: 'audio/wav' }
  } catch {
    return null
  }
}

/** MediaRecorder with a level meter (getUserMedia: macOS asks for the microphone once). */
export const browserRecorder: Recorder = {
  async start(onLevel) {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } })
    const mime = pickMime()
    const rec = new MediaRecorder(stream, mime ? { mimeType: mime } : undefined)
    const chunks: Blob[] = []
    rec.ondataavailable = (e) => e.data.size && chunks.push(e.data)
    const ctx = new AudioContext()
    const analyser = ctx.createAnalyser()
    analyser.fftSize = 1024
    ctx.createMediaStreamSource(stream).connect(analyser)
    const buf = new Float32Array(analyser.fftSize)
    let raf = 0
    const tick = () => {
      analyser.getFloatTimeDomainData(buf)
      onLevel(levelOf(buf))
      raf = requestAnimationFrame(tick)
    }
    raf = requestAnimationFrame(tick)
    const release = () => {
      cancelAnimationFrame(raf)
      stream.getTracks().forEach((t) => t.stop())
      void ctx.close()
    }
    rec.start(250)
    return {
      stop: () =>
        new Promise<Recorded>((resolve, reject) => {
          rec.onstop = async () => {
            release()
            const blob = new Blob(chunks, { type: rec.mimeType || mime || 'audio/webm' })
            chunks.length = 0
            if (!blob.size) return reject({ code: 'bad_audio', message: 'empty recording' })
            const wav = await toWav16k(blob)
            resolve(wav ?? { audio: new Uint8Array(await blob.arrayBuffer()), mime: blob.type })
          }
          rec.stop()
        }),
      cancel: () => {
        rec.onstop = () => release()
        chunks.length = 0
        if (rec.state !== 'inactive') rec.stop()
        else release()
      },
    }
  },
}

/** The recorder in use (a test's fake when installed). */
export function recorder(): Recorder {
  return (window as unknown as { __LH_FAKE_RECORDER__?: Recorder }).__LH_FAKE_RECORDER__ ?? browserRecorder
}

/** Recognize a recording; the audio is not kept anywhere. */
export function transcribe(r: Recorded, workspaceId?: string | null): Promise<SttResult> {
  return invoke('stt_transcribe', { audio: toBase64(r.audio), mime: r.mime, language: null, workspaceId: workspaceId ?? null })
}

/** Insert dictated text into a field's value at the caret, with spaces around as needed. */
export function insertDictation(value: string, caret: number, text: string): { value: string; caret: number } {
  const t = text.trim()
  if (!t) return { value, caret }
  const before = value.slice(0, caret)
  const after = value.slice(caret)
  const pre = before && !/\s$/.test(before) ? ' ' : ''
  const post = after && !/^\s/.test(after) ? ' ' : ''
  const v = before + pre + t + post + after
  return { value: v, caret: (before + pre + t).length }
}

/** ⌥Space anywhere in the window: a tap starts hands-free dictation, holding records until release. */
export const isPushToTalk = (e: { altKey: boolean; code: string; metaKey: boolean; ctrlKey: boolean; shiftKey?: boolean }) =>
  e.altKey && !e.metaKey && !e.ctrlKey && !e.shiftKey && e.code === 'Space' // ⌥⇧Space is quick ask

export const vs = {
  mic: 'Голосовой ввод',
  micHint: 'Нажмите и говорите — запись остановится сама после паузы. ⌥ Пробел — то же с клавиатуры; держите, чтобы записывать до отпускания',
  stop: 'Готово: распознать',
  cancel: 'Отменить',
  recording: 'Идёт запись',
  level: 'Громкость',
  transcribing: 'Распознаю…',
  nothingHeard: 'Речь не распознана — попробуйте ещё раз ближе к микрофону.',
  denied:
    'Нет доступа к микрофону. Откройте «Системные настройки → Конфиденциальность и безопасность → Микрофон» и включите Little Helper, затем попробуйте снова.',
  noDevice: 'Микрофон не найден. Подключите микрофон или гарнитуру.',
  failed: 'Запись не удалась.',
  setupTitle: 'Голосовой ввод',
  setupLocal:
    'Голос распознаётся на этом Mac: запись никуда не отправляется и удаляется сразу после распознавания. Текст появится в поле — отправляете его вы.',
  modelTitle: 'Нужна модель распознавания речи',
  modelText: (mb: number) =>
    `Один раз скачать около ${mb} МБ — дальше голос распознаётся на этом Mac, запись никуда не уходит. Когда модель скачается, запись начнётся сама.`,
  modelDownload: (mb: number) => `Скачать модель (${mb} МБ)`,
  modelProgress: 'Скачивание модели',
  modelFailed: 'Скачать не удалось',
  retry: 'Повторить',
  micTitle: 'macOS спросит доступ к микрофону',
  micText:
    'Сейчас появится системное окно «Little Helper запрашивает доступ к микрофону» — нажмите «Разрешить». Это окно и это объяснение — только один раз. Микрофон работает, только пока идёт запись: она останавливается сама после паузы.',
  micLater: 'Если откажете, доступ можно включить позже в «Системных настройках → Конфиденциальность и безопасность → Микрофон».',
  continue: 'Продолжить',
  record: 'Начать запись',
  modelReady: 'Модель готова. Можно диктовать.',
  notNow: 'Не сейчас',
  globalTitle: 'Мысль голосом → во «Входящие»',
  close: 'Закрыть',
  done: 'Готово',
}
