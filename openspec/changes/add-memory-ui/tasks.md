# Tasks

## 1. App

- [ ] 1.1 Commands proxying `/v1/memory/*`
- [ ] 1.2 Memory screen: list, search, filter, edit/forget/pin/private/history/erase with confirmation, source link
- [ ] 1.3 Review queue with accept (editable) / reject; sidebar badge
- [ ] 1.4 "Использованы факты (N)" under answers
- [ ] 1.5 Node tests: edit from the screen, source link, accept a replacement, facts shown under an answer

- [ ] 1.6 New threads stream from the first token: quick ask and main-window "new thread" do create_thread → follow → send_message (today the first deltas can be missed when the answer is fast; CI flake in `quick_question` on Linux, 2026-12-01)

## 2. CLI

- [ ] 2.1 `lh memory show <id>`; test: history printed

## 3. Verification

- [ ] 3.1 fmt, clippy, tests, node tests, `openspec validate --all --strict`
- [ ] 3.2 Live with the user: browse, edit, review a candidate, see facts under an answer
