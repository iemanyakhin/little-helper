# Spike A0: speech-to-text and text-to-speech on Russian

Standalone experiments for `docs/plans/audio.md` (stage A0). Not part of the product build:
`whisper-bench` has its own empty `[workspace]`, the Swift helper is built by hand.
Results and decision: `docs/adr/0009-audio-stt-tts.md`.

| Path | What |
|---|---|
| `phrases.tsv` | 20 reference phrases (`date=1` marks the 10 date phrases) |
| `run.sh` | Whole pipeline: `say` → WAV test set (+ pink noise via ffmpeg), model download, bench, score |
| `whisper-bench/` | Rust, `whisper-rs` 0.16 with Metal: transcribes a WAV dir, one JSON line per file (latency to first segment and total) |
| `apple-speech/` | Swift `SFSpeechRecognizer` helper (on-device only); never asks for permission without `--request-auth` |
| `score.py` | WER / CER (raw and with digits spelled out via `num2words`), date phrases kept |
| `results/` | Raw JSONL per run, `*.scored.tsv` per file, `summary.md`, `memory.txt` (peak footprint from `/usr/bin/time -l`) |

## Requirements

`ffmpeg` (Homebrew), `cmake` for `whisper-rs-sys` (`brew install cmake`, or `uv tool install cmake`
when formulae.brew.sh is unreachable), Rust, `uv`. Models (~1.75 GB for all four) go to the work dir
(`/tmp/a0` by default), not to the repo.

```sh
spikes/audio/run.sh            # ~15 min on M4; the very first Metal run compiles shaders (~45 s)
```

## Apple Speech (morning test, needs the user at the Mac)

Speech recognition permission was `notDetermined`, so the night run skipped it (asking would show a
system dialog). To test:

```sh
cd spikes/audio/apple-speech
swiftc -O transcribe.swift -o /tmp/a0/apple-stt \
  -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __info_plist -Xlinker Info.plist
/tmp/a0/apple-stt --status                         # no dialog: prints auth / availability
/tmp/a0/apple-stt --request-auth /tmp/a0/wav > /tmp/a0/results/apple.jsonl   # dialog once, then runs
uv run -q --with num2words python ../score.py ../phrases.tsv /tmp/a0/results/apple.jsonl
```

The embedded `Info.plist` carries `NSSpeechRecognitionUsageDescription`; without it TCC kills the
process. The dialog is attributed to the app that launched it (Terminal), not to Little Helper.
To revoke: System Settings → Privacy & Security → Speech Recognition.

## TTS

```sh
say -v '?' | grep ru_RU                      # installed Russian voices (here: only Milena, compact)
say -v Milena -r 190 -o out.aiff "Текст"     # AIFF, 22.05 kHz mono
say -v Milena --file-format=WAVE --data-format=LEI16@22050 -o out.wav "Текст"
ffmpeg -i out.aiff -c:a libopus -b:a 24k -ac 1 -application voip out.ogg   # Telegram sendVoice
```
