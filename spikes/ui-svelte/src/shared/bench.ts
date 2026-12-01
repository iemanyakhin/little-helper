// Shared (identical in both spikes): hooks the Playwright benchmark drives via
// `window.__lh`. Frame times are rAF deltas; the app only has to expose a tiny
// API (send / seed / clear / isStreaming).

export interface BenchApi {
  send(text: string): void
  seed(n: number): void
  clear(): void
  isStreaming(): boolean
  count(): number
}

export interface FrameStats {
  frames: number
  p50: number
  p95: number
  p99: number
  max: number
  /** Share of frames longer than 1.5 × 16.7 ms (a visibly dropped frame). */
  jank: number
}

function stats(deltas: number[]): FrameStats {
  const s = [...deltas].sort((a, b) => a - b)
  const q = (p: number) => s[Math.min(s.length - 1, Math.floor(p * s.length))] ?? 0
  return {
    frames: s.length,
    p50: q(0.5),
    p95: q(0.95),
    p99: q(0.99),
    max: s[s.length - 1] ?? 0,
    jank: s.length ? s.filter((d) => d > 25).length / s.length : 0,
  }
}

const nextFrame = () => new Promise<number>((r) => requestAnimationFrame(r))
const delay = (ms: number) => new Promise((r) => setTimeout(r, ms))

export function installBench(api: BenchApi): void {
  let recording: number[] | null = null
  let last = 0
  const loop = (ts: number) => {
    if (recording) {
      if (last) recording.push(ts - last)
      last = ts
      requestAnimationFrame(loop)
    }
  }

  const lh = {
    ...api,
    startFrames() {
      recording = []
      last = 0
      requestAnimationFrame(loop)
    },
    stopFrames(): FrameStats {
      const d = recording ?? []
      recording = null
      return stats(d)
    },
    /** Sends messages back to back for `ms`, returns how many replies streamed. */
    async streamFor(ms: number): Promise<number> {
      const end = performance.now() + ms
      let n = 0
      while (performance.now() < end) {
        api.send(`Сообщение ${n + 1}: что у меня на этой неделе?`)
        n++
        await delay(50)
        while (api.isStreaming()) await delay(50)
      }
      return n
    },
    /** Scrolls the chat up from the bottom at `px` per frame for at most `maxFrames`. */
    async scrollTop(px = 60, maxFrames = 600): Promise<FrameStats> {
      const el = document.querySelector<HTMLElement>('[data-testid="scroller"]')
      if (!el) throw new Error('no scroller')
      el.scrollTop = el.scrollHeight
      await nextFrame()
      lh.startFrames()
      for (let i = 0; i < maxFrames && el.scrollTop > 0; i++) {
        el.scrollTop -= px
        await nextFrame()
      }
      return lh.stopFrames()
    },
    /** Time from seed(n) to the next painted frame. */
    async seedTimed(n: number): Promise<number> {
      const t0 = performance.now()
      api.seed(n)
      await nextFrame()
      await nextFrame()
      return performance.now() - t0
    },
  }
  ;(window as unknown as { __lh: typeof lh }).__lh = lh
}
