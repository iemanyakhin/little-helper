import { describe, expect, it } from 'vitest'
import { insertDictation, isPushToTalk, levelOf, toBase64, wavBytes } from './voice'

describe('voice input helpers (add-voice-input)', () => {
  it('dictation goes in at the caret with spaces around', () => {
    expect(insertDictation('', 0, ' привет ')).toEqual({ value: 'привет', caret: 6 })
    expect(insertDictation('Напомни', 7, 'завтра')).toEqual({ value: 'Напомни завтра', caret: 14 })
    expect(insertDictation('а  б', 2, 'в')).toEqual({ value: 'а в б', caret: 3 })
    expect(insertDictation('аб', 1, 'в')).toEqual({ value: 'а в б', caret: 3 })
    expect(insertDictation('x', 1, '  ')).toEqual({ value: 'x', caret: 1 })
  })

  it('a 16 kHz mono WAV header and base64', () => {
    const w = wavBytes(new Float32Array([0, 1, -1]), 16_000)
    expect(w.length).toBe(44 + 6)
    expect(String.fromCharCode(...w.subarray(0, 4))).toBe('RIFF')
    const v = new DataView(w.buffer)
    expect(v.getUint32(24, true)).toBe(16_000)
    expect(v.getUint16(22, true)).toBe(1)
    expect(v.getInt16(46, true)).toBe(32767)
    expect(v.getInt16(48, true)).toBe(-32767)
    expect(toBase64(new Uint8Array([82, 73, 70, 70]))).toBe('UklGRg==')
    const big = new Uint8Array(100_000).fill(65)
    expect(atob(toBase64(big)).length).toBe(100_000)
  })

  it('level and the push-to-talk chord', () => {
    expect(levelOf(new Float32Array(64))).toBe(0)
    expect(levelOf(new Float32Array(64).fill(0.5))).toBe(1)
    expect(isPushToTalk({ altKey: true, code: 'Space', metaKey: false, ctrlKey: false })).toBe(true)
    expect(isPushToTalk({ altKey: true, code: 'Space', metaKey: true, ctrlKey: false })).toBe(false)
    expect(isPushToTalk({ altKey: false, code: 'Space', metaKey: false, ctrlKey: false })).toBe(false)
  })
})
