// The live end-of-speech rules (simplify-voice-ux); the same cases as the Rust reference
// `lh_voice::vad` tests.
import { describe, expect, it } from 'vitest'
import { DEFAULT_ENDPOINT, Endpointer, type Endpoint } from './vad'

const F = 30
function feed(e: Endpointer, frames: [number, number][]): [Endpoint, number] {
  let t = 0
  for (const [rms, n] of frames) {
    for (let i = 0; i < n; i++) {
      t += F
      const r = e.push(rms, F)
      if (r !== 'continue') return [r, t]
    }
  }
  return ['continue', t]
}
const ms = (x: number) => Math.round(x / F)

describe('vad endpointer (simplify-voice-ux)', () => {
  it('hands_free_recording_stops_after_the_speech', () => {
    const [r, t] = feed(new Endpointer(), [
      [0.002, ms(600)],
      [0.14, ms(1200)],
      [0.002, ms(5000)],
    ])
    expect(r).toBe('silence')
    expect(t).toBeGreaterThanOrEqual(3270)
    expect(t).toBeLessThanOrEqual(3360)
  })
  it('short pauses inside speech do not stop', () => {
    expect(feed(new Endpointer(), [[0.14, ms(800)], [0.002, ms(900)], [0.14, ms(800)]])[0]).toBe('continue')
  })
  it('no speech and clicks end as no_speech', () => {
    const e = new Endpointer()
    expect(feed(e, [[0.002, ms(2000)], [0.2, 2], [0.002, ms(7000)]])[0]).toBe('no_speech')
    expect(e.heard()).toBe(false)
  })
  it('a loud room raises the bar', () => {
    expect(feed(new Endpointer({ ...DEFAULT_ENDPOINT, noSpeechMs: 3000 }), [[0.03, ms(4000)]])[0]).toBe('no_speech')
    expect(feed(new Endpointer(), [[0.03, ms(1000)], [0.28, ms(1000)], [0.03, ms(2000)]])[0]).toBe('silence')
  })
  it('max length wins', () => {
    expect(feed(new Endpointer({ ...DEFAULT_ENDPOINT, maxMs: 900 }), [[0.14, ms(2000)]])[0]).toBe('max_length')
  })
})
