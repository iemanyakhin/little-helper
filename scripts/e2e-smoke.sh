#!/usr/bin/env bash
# End-to-end smoke run of Little Helper through the `lh` CLI (docs/acceptance/e2e-scenario.md,
# part B). Starts a scratch daemon (example `e2e_daemon`: lhd with the offline scripted model,
# fake voices and a fake speech recognizer) on a free loopback port over a temp LH_HOME with
# LH_SECRET_STORE=memory, runs the main flows, prints a summary table and exits non-zero when a
# step fails. Touches nothing of the user's: its own HOME, LH_HOME and projects root under a temp
# folder that is deleted at the end; no Keychain, no network, never the real service.
#
#   scripts/e2e-smoke.sh            build (debug) and run
#   LH_E2E_NO_BUILD=1 …             use the binaries already in $CARGO_TARGET_DIR/debug
#   LH_E2E_KEEP=1 …                 keep the temp folder (its path is printed) for a look
#   LH_E2E_VERBOSE=1 …              print every command's output
set -u

REPO="$(cd "$(dirname "$0")/.." && pwd)"
TARGET="${CARGO_TARGET_DIR:-$REPO/target}"
BIN="$TARGET/debug"

if [ "${LH_E2E_NO_BUILD:-0}" != "1" ]; then
  echo "== build: lh and the scratch daemon (example e2e_daemon)"
  (cd "$REPO" && cargo build -q -p lh-cli -p lhd --bin lh --example e2e_daemon --features lhd/testing) || {
    echo "build failed" >&2
    exit 1
  }
fi
LH_BIN="$BIN/lh"
DAEMON_BIN="$BIN/examples/e2e_daemon"
for b in "$LH_BIN" "$DAEMON_BIN"; do
  [ -x "$b" ] || { echo "missing $b (build first or unset LH_E2E_NO_BUILD)" >&2; exit 1; }
done

TMP="$(mktemp -d "${TMPDIR:-/tmp}/lh-e2e.XXXXXX")"
# resolve /tmp → /private/tmp on macOS: the daemon prints canonical paths
TMP="$(cd "$TMP" && pwd -P)"
LH_HOME_DIR="$TMP/lh-home"
FAKE_HOME="$TMP/home"
PROJECTS="$TMP/projects"
mkdir -p "$LH_HOME_DIR/config" "$FAKE_HOME" "$PROJECTS"
cat >"$LH_HOME_DIR/config/settings.yaml" <<EOF
default_model: fake/echo
memory:
  engine: sqlite
time:
  tz: Europe/Moscow
modules:
  productivity:
    enabled: true
projects:
  root: $PROJECTS
EOF

DAEMON_PID=""
cleanup() {
  if [ -n "$DAEMON_PID" ]; then
    kill "$DAEMON_PID" 2>/dev/null
    wait "$DAEMON_PID" 2>/dev/null
  fi
  if [ "${LH_E2E_KEEP:-0}" = "1" ]; then
    echo "kept: $TMP"
  else
    rm -rf "$TMP"
  fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# Everything below runs with the temp HOME and LH_HOME: no real data, no OS secret store.
export HOME="$FAKE_HOME" LH_HOME="$LH_HOME_DIR" LH_SECRET_STORE=memory LH_LANG=ru LH_OCR=off
unset XDG_CONFIG_HOME XDG_DATA_HOME LH_API_TOKEN LH_LISTEN

"$DAEMON_BIN" serve --home "$LH_HOME_DIR" --listen 127.0.0.1:0 --addr-file "$TMP/addr" \
  >"$TMP/daemon.out" 2>"$TMP/daemon.log" &
DAEMON_PID=$!
for _ in $(seq 1 300); do
  [ -s "$TMP/addr" ] && break
  kill -0 "$DAEMON_PID" 2>/dev/null || break
  sleep 0.1
done
if [ ! -s "$TMP/addr" ]; then
  echo "the scratch daemon did not start:" >&2
  cat "$TMP/daemon.log" >&2
  exit 1
fi
export LH_DAEMON="$(cat "$TMP/addr")"
echo "== scratch daemon at $LH_DAEMON, LH_HOME=$LH_HOME_DIR"

lh() { "$LH_BIN" "$@"; }

# ---- steps -------------------------------------------------------------------------------
NAMES=()
RESULTS=()
TIMES=()
FAILED=0
OUT=""

now_ms() { python3 -c 'import time; print(int(time.time()*1000))' 2>/dev/null || echo $(($(date +%s) * 1000)); }

# step "<name>" "<expected substring>"… -- <command…>
# Passes when the command exits 0 and its output (stdout+stderr) has every expected substring.
# The output is left in $OUT for the next steps.
step() {
  local name="$1"
  shift
  local expect=()
  while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
    expect+=("$1")
    shift
  done
  shift
  local t0 t1 rc missing=""
  t0=$(now_ms)
  OUT="$("$@" 2>&1)"
  rc=$?
  t1=$(now_ms)
  if [ "$rc" -ne 0 ]; then
    missing="exit $rc"
  else
    local e
    for e in ${expect[@]+"${expect[@]}"}; do
      case "$OUT" in
        *"$e"*) ;;
        *) missing="${missing:+$missing; }no «${e}»" ;;
      esac
    done
  fi
  NAMES+=("$name")
  TIMES+=("$((t1 - t0))")
  if [ -z "$missing" ]; then
    RESULTS+=("ok")
    printf '  ok    %s\n' "$name"
    [ "${LH_E2E_VERBOSE:-0}" = "1" ] && printf '%s\n' "$OUT" | sed 's/^/        /'
  else
    RESULTS+=("FAIL")
    FAILED=$((FAILED + 1))
    printf '  FAIL  %s: %s\n' "$name" "$missing"
    printf '        $ %s\n' "$*"
    printf '%s\n' "$OUT" | head -40 | sed 's/^/        /'
  fi
}

# check "<name>" "<why>" <test…>: a step that is a shell test, not a command's output
check() {
  local name="$1" why="$2"
  shift 2
  if "$@"; then step "$name" -- true; else step "$name" -- sh -c "echo '$why'; exit 1"; fi
}

# The first "id" in JSON output.
json_id() { printf '%s\n' "$1" | sed -n 's/.*"id": *"\([^"]*\)".*/\1/p' | head -1; }

# wait_for "<expected>" <command…>: retry for up to 20 s until the output has the substring
wait_for() {
  local want="$1"
  shift
  local out
  for _ in $(seq 1 100); do
    out="$("$@" 2>&1)"
    case "$out" in *"$want"*) printf '%s\n' "$out"; return 0 ;; esac
    sleep 0.2
  done
  printf '%s\n' "$out"
  return 1
}

# wait_index_ready <files>: poll the index status API (`lh index status --json`, up to 30 s)
# until no sync runs ("state": "idle") and <files> files are counted. A file is counted only
# once its batch is committed and visible to search, so search right after this sees it — no
# fixed sleep (CI on 2026-12-04 searched while the sync still ran and found nothing).
wait_index_ready() {
  local want="$1" out
  for _ in $(seq 1 150); do
    out="$(lh index status --json 2>&1)"
    case "$out" in
      *'"state": "idle"'*'"files": '"$want",*|*'"files": '"$want",*'"state": "idle"'*)
        printf '%s\n' "$out"
        return 0
        ;;
    esac
    sleep 0.2
  done
  printf '%s\n' "$out"
  return 1
}

echo "== flows"

# daemon
step "status" "running" -- lh status

# capture: text, then voice (fake recognizer) — both land in the Inbox with a suggested date
step "capture text" "Сохранено во «Входящие»" '("завтра")' \
  -- lh capture "купить батарейки для пульта, записаться к стоматологу завтра"
step "inbox has it" '"channel": "cli"' -- lh inbox list --json
SPLIT_ID="$(json_id "$OUT")"
"$DAEMON_BIN" wav "$TMP/voice.wav"
step "capture voice (lh listen --capture)" '"text": "Позвонить в автосервис завтра"' '"ref": "voice"' \
  -- lh listen --capture --json --file "$TMP/voice.wav"
VOICE_ID="$(json_id "$OUT")"
step "inbox list" "купить батарейки" "Позвонить в автосервис завтра" -- lh inbox list

# clarify: one item splits into two actions, the voice item is one action with a date
step "clarify (split suggestion)" '"parts"' "Записаться к стоматологу завтра" -- lh inbox clarify --json "$SPLIT_ID"
step "accept split: both parts" "«Купить батарейки для пульта»" "«Записаться к стоматологу завтра»" -- lh inbox accept "$SPLIT_ID"
step "clarify voice item" "@телефон" -- lh inbox clarify --json "$VOICE_ID"
step "accept voice item" "→ next «Позвонить в автосервис завтра»" -- lh inbox accept "$VOICE_ID"
step "inbox empty" "[]" -- lh inbox list --json

# lists and «what now»
step "actions by context" "@телефон" "@компьютер" "Позвонить в автосервис" -- lh actions
step "what now (@телефон)" "Позвонить в автосервис" -- lh actions --now --context @телефон

# workspace project from a template
step "templates" "documents" -- lh template list
step "new project from template" '"name": "Отчёт Q4"' '"template": "documents"' \
  -- lh new --template documents "Отчёт Q4" --in "$PROJECTS" --json
DOCS="$PROJECTS/Отчёт Q4/inbox"
step "project list" "Отчёт Q4" "(documents)" -- lh project list

# office read/search on generated fixtures (index follows the project folder)
step "fixtures" "Бюджет.xlsx" -- "$DAEMON_BIN" fixtures "$DOCS"
step "index picks the files up" '"state": "idle"' '"files": 8' -- wait_index_ready 8
step "search with a cell locator" "Бюджет.xlsx" "Лист1!A4" -- lh search "итоговый бюджет"
step "search in project with a paragraph locator" "Отчёт.docx" "абзац" -- lh search "выручка" --project "Отчёт Q4"

# office edit and undo
XLSX="$DOCS/Бюджет.xlsx"
OPS='[{"op":"set_cell","cell":"Лист1!C3","value":900000}]'
BEFORE="$(cksum <"$XLSX")"
step "office diff" "Лист1!C3" "854500" "900000" -- lh office diff "$XLSX" "$OPS"
step "office apply" "Готово: 1 изм." "lh office undo" -- lh office apply --yes "$XLSX" "$OPS"
check "file changed" "the file is the same after apply" test "$(cksum <"$XLSX")" != "$BEFORE"
step "office history" "Бюджет.xlsx" -- lh office history
step "office undo («Отменить»)" "Возвращена версия до правки" -- lh office undo "$XLSX"
check "file restored byte for byte" "the file differs from the original after undo" test "$(cksum <"$XLSX")" = "$BEFORE"

# people
step "people capture" '"name": "Марина Соколова"' '"when": "вчера"' -- lh people capture "Созвонился вчера: Марина Соколова ищет дизайнера для лендинга" --json
PROPOSAL="$(json_id "$OUT")"
step "people accept" "Новый человек: Марина Соколова" -- lh people accept "$PROPOSAL"
step "people show" "последний контакт 1 день назад" "ищет дизайнера для лендинга" -- lh people show "Марина Соколова"
step "people rm (restorable)" "Удалён: Марина Соколова" "lh people restore" -- lh people rm "Марина Соколова"
check "the person's facts left memory" "a fact about the deleted person is still listed" sh -c "! '$LH_BIN' memory list | grep -q 'ищет дизайнера'"
step "people deleted" "Марина Соколова" -- lh people deleted
PERSON="$(printf '%s\n' "$OUT" | awk '{print $1; exit}')"
step "people restore (undo delete)" "Восстановлен: Марина Соколова" -- lh people restore "$PERSON"
step "restored person page" "ищет дизайнера для лендинга" -- lh people show "Марина Соколова"

# goals: progress computed by code, check-in, reflection
step "goal add" '"title": "Пробежать полумарафон"' -- lh goals add "Пробежать полумарафон" --framework smart --target "к маю" --metric "Км в неделю:5:30:км" --json
GOAL="$(json_id "$OUT")"
step "goal check-in → 28%" "28%" "12 / 30 км" -- lh goals checkin "$GOAL" 12 --note "первая неделя"
step "goal reflection" "Рефлексия сохранена" -- lh goals reflect "$GOAL" --no-summary -a "Пробежал 12 км" -a "Почти по плану" -a "Погода"

# a task project with a dated action (for the review and the diagrams)
step "capture for a project" '"status": "inbox"' -- lh capture "собрать цифры для отчёта завтра" --json
ITEM="$(json_id "$OUT")"
step "clarify" '"next_action": "Собрать цифры для отчёта завтра"' -- lh inbox clarify --json "$ITEM"
step "accept into task project" "in project «Отчёт Q4»" -- lh inbox accept "$ITEM" --project "Отчёт Q4" --estimate 120
step "projects (outcomes)" "Отчёт Q4" "следующих: 1" -- lh projects

# weekly review
step "weekly review" "Итоги недели" "Позвонить в автосервис завтра" "Пробежать полумарафон" -- lh review --fresh
step "review accept" "Принято" -- lh review accept 1
step "review finish" "Обзор завершён" -- lh review finish

# reminders
step "remind" "Напомню" "позвонить Марине" -- lh remind завтра в 10 позвонить Марине
step "reminders" '"status": "scheduled"' -- lh reminders --json
REMINDER="$(json_id "$OUT")"
step "reminder cancel" "" -- lh reminders cancel "$REMINDER"

# chat and its organisation
step "chat" "echo: Привет" -- lh chat "Привет"
THREAD="$(printf '%s\n' "$OUT" | sed -n 's/^thread: //p' | head -1)"
step "thread move to project" "Перемещён в «Отчёт Q4»" -- lh thread move "$THREAD" "Отчёт Q4"
step "threads of the project" "$THREAD" -- lh threads --project "Отчёт Q4"
step "thread archive" "В архиве" -- lh thread archive "$THREAD"
step "archive list" "$THREAD" -- lh threads --archived
step "thread unarchive" "Вернул из архива" -- lh thread unarchive "$THREAD"
step "thread delete" "Удалён" "lh thread restore" -- lh thread delete "$THREAD"
step "deleted list" "$THREAD" -- lh threads --deleted
step "thread restore (undo delete)" "Восстановлен" -- lh thread restore "$THREAD"
step "search threads" "$THREAD" -- lh threads --search "Привет"

# diagrams: the model calls diagram_data, dates come from code
step "Gantt (diagram_data)" "tool diagram_data ok" '```mermaid' "gantt" "Собрать цифры для отчёта завтра" -- lh chat "diagram:gantt Отчёт Q4"
step "mind map (diagram_data)" "tool diagram_data ok" "mindmap" "root((Отчёт Q4))" -- lh chat "diagram:mindmap Отчёт Q4"

# speech: fake voices and recognizer
step "say" "Озвучиваю" -- lh say "Проверка голоса."
step "voices" "Milena" -- lh say --voices
step "listen" '"text": "Позвонить в автосервис завтра"' '"engine": "local/whisper"' -- lh listen --json --file "$TMP/voice.wav"

# memory
step "memory add" "remembered" "Предпочитаю созвоны после 11:00" -- lh memory add "Предпочитаю созвоны после 11:00"
FACT="$(printf '%s\n' "$OUT" | sed -n 's/^remembered: \([^ ]*\).*/\1/p')"
step "memory private" "" -- lh memory private "$FACT"
step "memory list" "Предпочитаю созвоны после 11:00" -- lh memory list
step "memory forget" "" -- lh memory forget "$FACT"
check "forgotten fact is gone" "the fact is still listed" sh -c "! '$LH_BIN' memory list | grep -q 'созвоны после 11:00'"

# settings
step "settings get" "Europe/Moscow" -- lh settings get time.tz

# ---- summary -----------------------------------------------------------------------------
echo
# the step name goes last: printf pads by bytes, which breaks columns of Cyrillic text
echo "|  # | result |    ms | step"
echo "|----|--------|-------|------"
i=0
while [ "$i" -lt "${#NAMES[@]}" ]; do
  printf '| %2d | %-6s | %5s | %s\n' "$((i + 1))" "${RESULTS[$i]}" "${TIMES[$i]}" "${NAMES[$i]}"
  i=$((i + 1))
done
echo
if [ "$FAILED" -gt 0 ]; then
  echo "e2e smoke: $FAILED of ${#NAMES[@]} steps FAILED (daemon log: $TMP/daemon.log; LH_E2E_KEEP=1 keeps it)"
  if [ "${LH_E2E_KEEP:-0}" != "1" ]; then
    echo "--- daemon log (tail)"
    tail -30 "$TMP/daemon.log"
  fi
  exit 1
fi
echo "e2e smoke: all ${#NAMES[@]} steps passed"
