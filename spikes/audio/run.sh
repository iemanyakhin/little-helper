#!/usr/bin/env bash
# A0 spike: synthesise the test set, run whisper.cpp models, score. No microphone, no prompts.
# Usage: spikes/audio/run.sh [work dir, default /tmp/a0]
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
W="${1:-/tmp/a0}"
mkdir -p "$W/wav" "$W/models" "$W/results"
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"   # cmake: `uv tool install cmake` if brew is unavailable
: "${CARGO_TARGET_DIR:=$HOME/Projects/little-helper/target}"; export CARGO_TARGET_DIR

# 1. Test set: Milena at two rates (Yuri is not installed by default), 3 files with pink noise.
tail -n +2 "$HERE/phrases.tsv" | while IFS=$'\t' read -r id _ text; do
  for rate in 175 215; do
    say -v Milena -r "$rate" -o "$W/$id.aiff" "$text"
    ffmpeg -loglevel error -y -i "$W/$id.aiff" -ar 16000 -ac 1 -c:a pcm_s16le "$W/wav/${id}_milena$rate.wav"
  done
  rm -f "$W/$id.aiff"
done
for id in p01 p05 p12; do
  ffmpeg -loglevel error -y -i "$W/wav/${id}_milena175.wav" \
    -f lavfi -i "anoisesrc=color=pink:amplitude=0.08:sample_rate=16000" \
    -filter_complex "[0][1]amix=inputs=2:duration=first:normalize=0" \
    -ar 16000 -ac 1 -c:a pcm_s16le "$W/wav/${id}_noise.wav"
done

# 2. Models (~1.75 GB total).
for m in base small medium-q5_0 large-v3-turbo-q5_0; do
  [ -s "$W/models/ggml-$m.bin" ] || curl -sL --fail -o "$W/models/ggml-$m.bin" \
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-$m.bin"
done

# 3. Bench (peak RAM from /usr/bin/time -l) and score.
(cd "$HERE/whisper-bench" && cargo build --release)
B="$CARGO_TARGET_DIR/release/whisper-bench"
P="Little Helper, OpenSpec, ГОСТ, Telegram, Kubernetes, Docker, iCal, пул-реквест, созвон."
for m in base small medium-q5_0 large-v3-turbo-q5_0; do
  /usr/bin/time -l "$B" "$W/models/ggml-$m.bin" "$W/wav" > "$W/results/$m.jsonl" 2> "$W/results/$m.err"
  /usr/bin/time -l "$B" "$W/models/ggml-$m.bin" "$W/wav" --flash --prompt "$P" \
    > "$W/results/$m+prompt+flash.jsonl" 2> "$W/results/$m+prompt+flash.err"
done
grep -H "peak memory footprint" "$W"/results/*.err
uv run -q --with num2words python "$HERE/score.py" "$HERE/phrases.tsv" "$W"/results/*.jsonl
