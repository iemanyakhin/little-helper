# Fixtures for lh-models tests

Layout: `<protocol>/<case>.sse` (response stream as sent by the server), `<case>.json` (error or
catalog body), `<case>.request.json` (golden request body the adapter must build).

## Status: doc-derived

**Every fixture here is doc-derived, not recorded.** No API keys existed when they were written
(2026-12-01). They follow the event shapes in the providers' official docs:

| Protocol | Source |
|---|---|
| `openai-responses` | OpenAI API reference, "Responses streaming events" (`developers.openai.com/api/reference/resources/responses/streaming-events.md`) and the function-calling guide (streaming section) |
| `anthropic-messages` | Anthropic docs, "Streaming Messages" (event flow, `input_json_delta`, `error` event) |
| `chat-completions` | OpenAI Chat Completions streaming chunk object; Kimi `platform.kimi.ai/docs/api/chat` (usage chunk with `choices: []`, `[DONE]`) and `/docs/api/errors`; OpenRouter `openrouter.ai/docs/api/reference/streaming` (`: OPENROUTER PROCESSING` comments, mid-stream error chunk) |

Ids, model names and token counts are illustrative. Equivalent cases (`text`, `tool_call`) carry
the same text, tool call and usage numbers in all three protocols, so the cross-protocol test can
compare event sequences.

## Re-recording

Once keys exist (task 6.2), run the ignored recorder, which sends live requests and writes
`live_<case>.sse` next to these files:

```sh
LH_RECORD=1 cargo test -p lh-models --test record -- --ignored
```

Then compare against the doc-derived cases, fix parsers if needed, and mark replaced cases as
"recorded <date>" here.

## Golden requests

`*.request.json` are what the adapters produce for the canonical requests in `tests/common`. To
regenerate after an intended change: `LH_BLESS=1 cargo test -p lh-models --test adapters`, then
review the diff.
