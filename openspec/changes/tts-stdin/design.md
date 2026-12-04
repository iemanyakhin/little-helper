## Context

`lhd` renders each paragraph with a helper process. `say`, espeak-ng and the Linux `piper` binary read the text from stdin. Downloaded Piper voices use `sherpa-onnx-offline-tts` 1.13.8 (the macOS Piper build does not start, and sherpa-onnx 2.x dropped espeak; see ADR 0009).

## Findings (2026-12-04)

- `sherpa-onnx/csrc/sherpa-onnx-offline-tts.cc` (v1.13.8 and master): `po.NumArgs()` must be exactly 1. The text is that positional argument. There is no stdin or file option.
- `ParseOptions::ReadConfigFile` (`--config=<file>`) accepts only `--x=y` lines, so a positional argument cannot come from a file.

## Decision

Keep the argument for this helper only. Who can see it, and for how long: macOS shows another process's arguments only to the same user (and root); on Linux `/proc/<pid>/cmdline` is readable by other local users unless `/proc` is mounted with `hidepid`. The helper runs about a second per paragraph. The text never goes to disk or the log, and the helper's stderr echoes it and is discarded.

## Later option

If it ever matters: a tiny helper process of our own that links the sherpa-onnx C API (`libsherpa-onnx-c-api`, shipped in the same archive) and reads stdin. It would live outside the workspace crates, which forbid `unsafe`, and would need its own build and signing.
