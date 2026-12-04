// End of speech while recording (change simplify-voice-ux): the same energy rules and
// constants as `lh_voice::vad::Endpointer` (crates/lh-voice/src/vad.rs, the reference with the
// Rust tests). A hands-free recording stops after `silenceMs` of quiet that follows speech, or
// after `noSpeechMs` when nobody spoke. Levels are RMS of the microphone signal (full scale 1).

export const MIN_SPEECH_RMS = 0.012
export const NOISE_FACTOR = 2.5
/** The first frames only measure the room. */
export const CALIBRATION_FRAMES = 3

export interface EndpointConfig {
  silenceMs: number
  noSpeechMs: number
  minSpeechMs: number
  maxMs: number
}

export const DEFAULT_ENDPOINT: EndpointConfig = { silenceMs: 1500, noSpeechMs: 8000, minSpeechMs: 240, maxMs: 300_000 }

export type Endpoint = 'continue' | 'silence' | 'no_speech' | 'max_length'

export const isSpeech = (rms: number, floor: number) => rms >= MIN_SPEECH_RMS && rms >= floor * NOISE_FACTOR

export class Endpointer {
  private floor: number | null = null
  private frames = 0
  private elapsed = 0
  private speech = 0
  private quiet = 0
  private cfg: EndpointConfig
  constructor(cfg: EndpointConfig = DEFAULT_ENDPOINT) {
    this.cfg = cfg
  }

  /** Enough speech came to count as having spoken. */
  heard(): boolean {
    return this.speech >= this.cfg.minSpeechMs
  }

  /** Feed one frame: its RMS and length in ms. */
  push(rms: number, ms: number): Endpoint {
    this.frames += 1
    let speech = false
    if (this.frames <= CALIBRATION_FRAMES) {
      this.floor = this.floor === null ? rms : Math.min(this.floor, rms)
    } else {
      speech = isSpeech(rms, this.floor ?? 0)
      if (!speech) {
        const f = this.floor ?? rms
        this.floor = rms < f ? f * 0.5 + rms * 0.5 : f * 0.995 + rms * 0.005
      }
    }
    this.elapsed += ms
    if (speech) {
      this.speech += ms
      this.quiet = 0
    } else {
      this.quiet += ms
    }
    if (this.elapsed >= this.cfg.maxMs) return 'max_length'
    if (this.heard() && this.quiet >= this.cfg.silenceMs) return 'silence'
    if (!this.heard() && this.elapsed >= this.cfg.noSpeechMs) return 'no_speech'
    return 'continue'
  }
}
