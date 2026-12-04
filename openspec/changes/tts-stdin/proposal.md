## Why

The PR #23 note: the text being read aloud should not appear in a helper's process arguments, where other processes can see it.

## What Changes

- A requirement that the system voices get the text on stdin: `say` (`-f -`), espeak-ng (`--stdin`) and Linux Piper (stdin) already do; the existing test now maps to it.
- No code change for downloaded Piper voices: they run through `sherpa-onnx-offline-tts` 1.13.8, which takes the text only as its one positional argument. The source was checked at v1.13.8 and on master (2026-12-04): it has no stdin or text-file mode, and `--config` files take only `--x=y` options. The limitation is recorded in ADR 0009 with the option for later.

## Capabilities

### Modified Capabilities
- `speech`: text on stdin for the system voices; the documented exception.

## Impact

Docs only (`docs/adr/0009-audio-stt-tts.md`, `openspec/changes/simplify-voice-ux/design.md`); the test `lh-platform` `speech::tests::render_commands_take_text_on_stdin`.
