# Tasks

## 1. App

- [x] 1.1 Commands proxying `/v1/memory/*`
- [x] 1.2 Memory screen: list, search, filter, edit/forget/pin/private/history/erase with confirmation, source link
- [x] 1.3 Review queue with accept (editable) / reject; sidebar badge
- [x] 1.4 "Использованы факты (N)" under answers
- [x] 1.5 Node tests: edit from the screen, source link, accept a replacement, facts shown under an answer

- [x] 1.6 New threads stream from the first token: quick ask and main-window "new thread" do create_thread → follow → send_message (today the first deltas can be missed when the answer is fast; CI flake in `quick_question` on Linux, 2026-12-01)

## 2. CLI

- [x] 2.1 `lh memory show <id>`; test: history printed

## 3. Verification

- [x] 3.1 fmt, clippy, tests, node tests, `openspec validate --all --strict`
- [x] 3.2 Live with the user: browse, edit, review a candidate, see facts under an answer
  - Steps (real data dir, by the user): `CARGO_BUILD_JOBS=2 cargo build -p lh-desktop`; `scripts/build-dev.sh`; `lh service restart`; start `target/debug/lh-desktop`.
    1. Sidebar → «Память»: facts listed with kind, «закреплён»/«приватный», «с ДАТА», «из разговора» or «добавлено вручную»; search and the kind filter narrow the list.
    2. «Изменить» a fact → new text in the list; «История» shows the old text with its period. Try «Закрепить», «Сделать приватным», «Забыть»; «Стереть» shows the confirmation with the fact text (Enter does not erase).
    3. «из разговора» opens the source thread with the message highlighted.
    4. In a new chat write «Я переехал в <город>» → after the answer the «Память» badge shows 1 (within ~5 s); on the Memory screen the candidate shows «заменит: …»; edit and «Принять» → new fact current, old in its history.
    5. Ask «Где я живу?» → under the answer «Использованы факты (N)»; expand → texts, clicking one opens it on the Memory screen.
    6. Quick ask (⌥⇧Space) and «Новый разговор»: the first answer streams token by token.
  - 2026-12-01 live (user, real data, rebuilt app): user confirmed the Memory screen works.
