#!/usr/bin/env bash
# Demo data for the manual end-to-end walkthrough (docs/acceptance/e2e-scenario.md).
#
#   scripts/e2e-demo-data.sh create   create the fictional demo data in the running service
#   scripts/e2e-demo-data.sh status   what was created (the manifest)
#   scripts/e2e-demo-data.sh remove   remove exactly what `create` made, and the tasks that came
#                                     out of its Inbox items; nothing else is touched
#
# Everything goes through the `lh` CLI (and, for tasks and task projects that the CLI cannot
# create or delete, the daemon's HTTP API with the same token the CLI uses). Every created id is
# written to a manifest before anything else happens, so `remove` deletes only those ids. All
# names are fictional and marked «(демо)». People are not created: the daemon has no way to
# delete a person yet (see the walkthrough, step «Люди»).
#
# Environment: LH_DAEMON / LH_HOME as for `lh` (default: the user's service); LH_BIN — the `lh`
# to use (default: `lh` on PATH, else target/debug/lh); LH_DEMO_DIR — where the demo project
# folder goes (default: ~/Documents/Little Helper Demo; created by `create`, deleted by `remove`
# only when `create` made it).
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
TARGET="${CARGO_TARGET_DIR:-$REPO/target}"
if [ -n "${LH_BIN:-}" ]; then
  LH="$LH_BIN"
elif command -v lh >/dev/null 2>&1; then
  LH="$(command -v lh)"
else
  LH="$TARGET/debug/lh"
fi
[ -x "$LH" ] || { echo "no lh binary: set LH_BIN or run scripts/build-dev.sh" >&2; exit 1; }
command -v python3 >/dev/null || { echo "python3 is needed to read JSON" >&2; exit 1; }
command -v curl >/dev/null || { echo "curl is needed" >&2; exit 1; }

# The daemon's data folder (where the API token lives), as lh-platform::paths computes it.
if [ -n "${LH_HOME:-}" ]; then
  DATA="$LH_HOME/data"
elif [ "$(uname)" = "Darwin" ]; then
  DATA="$HOME/Library/Application Support/Little Helper"
else
  DATA="${XDG_DATA_HOME:-$HOME/.local/share}/little-helper"
fi
BASE="${LH_DAEMON:-http://127.0.0.1:38470}"
MANIFEST="$DATA/e2e-demo/manifest.tsv"
DEMO_DIR="${LH_DEMO_DIR:-$HOME/Documents/Little Helper Demo}"
PROJECT_NAME="Отчёт Q4 (демо)"

lh() { "$LH" "$@"; }
json() { python3 -c "import json,sys; d=json.load(sys.stdin); print($1)"; }
token() {
  if [ -n "${LH_API_TOKEN:-}" ]; then printf '%s' "$LH_API_TOKEN"; else tr -d '\n' <"$DATA/api-token"; fi
}
api() { # api METHOD PATH [JSON]
  local args=(-sS -f -X "$1" -H "Authorization: Bearer $(token)" -H "Content-Type: application/json")
  [ $# -ge 3 ] && args+=(--data "$3")
  curl "${args[@]}" "$BASE$2"
}
record() { printf '%s\t%s\t%s\n' "$1" "$2" "$3" >>"$MANIFEST"; }

create() {
  lh status >/dev/null || { echo "the service does not answer at $BASE (lh status)" >&2; exit 1; }
  if [ -s "$MANIFEST" ]; then
    echo "demo data already exists ($MANIFEST); run «$0 remove» first" >&2
    exit 1
  fi
  mkdir -p "$(dirname "$MANIFEST")"
  : >"$MANIFEST"
  echo "== creating demo data (manifest: $MANIFEST)"

  # Inbox: one item that splits into two actions, one idea
  local id
  id=$(lh capture "купить батарейки для пульта, записаться к стоматологу завтра" --json | json 'd["id"]')
  record inbox "$id" "купить батарейки…, записаться к стоматологу"
  id=$(lh capture "идея (демо): подарить коллеге книгу по типографике" --json | json 'd["id"]')
  record inbox "$id" "идея (демо): книга по типографике"

  # a task project with dated actions (lists, «Сегодня», Гант, «Итоги недели»)
  local pid
  pid=$(api POST /v1/projects "{\"outcome\": \"$PROJECT_NAME\"}" | json 'd["project"]["id"]')
  record task_project "$pid" "$PROJECT_NAME"
  local today tomorrow nextweek
  today=$(python3 -c 'import datetime; print(datetime.date.today())')
  tomorrow=$(python3 -c 'import datetime; print(datetime.date.today()+datetime.timedelta(days=1))')
  nextweek=$(python3 -c 'import datetime; print(datetime.date.today()+datetime.timedelta(days=6))')
  for spec in "Собрать цифры продаж (демо)|@компьютер|$today|60" \
    "Написать выводы отчёта (демо)|@компьютер|$nextweek|180" \
    "Позвонить в типографию (демо)|@телефон|$tomorrow|10"; do
    IFS='|' read -r title ctx due est <<<"$spec"
    id=$(api POST /v1/tasks "{\"title\": \"$title\", \"project_id\": \"$pid\", \"contexts\": [\"$ctx\"], \"due\": \"$due\", \"estimate_min\": $est}" | json 'd["id"]')
    record task "$id" "$title"
  done

  # a workspace project from the «documents» template with generated office files
  if [ ! -e "$DEMO_DIR" ]; then
    mkdir -p "$DEMO_DIR"
    record dir "$DEMO_DIR" "demo folder (made by create)"
  fi
  local ws
  ws=$(lh new --template documents "$PROJECT_NAME" --in "$DEMO_DIR" --json | json 'd["workspace"]["id"]')
  record workspace "$ws" "$DEMO_DIR/$PROJECT_NAME"
  local example="$TARGET/debug/examples/e2e_daemon"
  if [ ! -x "$example" ]; then
    echo "== building the fixture generator (example e2e_daemon)"
    (cd "$REPO" && cargo build -q -p lhd --example e2e_daemon --features testing)
  fi
  "$example" fixtures "$DEMO_DIR/$PROJECT_NAME/inbox" >/dev/null

  # a goal with a metric
  id=$(lh goals add "Пробежать полумарафон (демо)" --framework smart --target "к маю" \
    --metric "Км в неделю:5:30:км" --json | json 'd.get("goal", d)["id"]')
  record goal "$id" "Пробежать полумарафон (демо)"

  # a reminder and a fact
  id=$(lh remind --at "завтра в 10" "позвонить в типографию (демо)" --json | json 'd["id"]')
  record reminder "$id" "позвонить в типографию (демо)"
  id=$(lh memory add "(демо) Предпочитаю созвоны после 11:00" --kind preference | sed -n 's/^remembered: \([^ ]*\).*/\1/p')
  [ -n "$id" ] && record fact "$id" "(демо) созвоны после 11:00"

  echo "== done:"
  status
}

status() {
  if [ ! -s "$MANIFEST" ]; then
    echo "no demo data ($MANIFEST)"
    return
  fi
  awk -F'\t' '{ printf "  %-13s %s  %s\n", $1, $2, $3 }' "$MANIFEST"
}

remove() {
  if [ ! -s "$MANIFEST" ]; then
    echo "no demo data to remove ($MANIFEST)"
    return
  fi
  lh status >/dev/null || { echo "the service does not answer at $BASE (lh status)" >&2; exit 1; }
  echo "== removing demo data listed in $MANIFEST"
  local failed=0 kind id note
  # tasks that came out of the demo Inbox items (clarified during the walkthrough)
  local inbox_ids
  inbox_ids=$(awk -F'\t' '$1 == "inbox" { print $2 }' "$MANIFEST" | paste -sd, -)
  if [ -n "$inbox_ids" ]; then
    for id in $(api GET "/v1/tasks?status=all" | python3 -c "
import json, sys
ids = set('$inbox_ids'.split(','))
d = json.load(sys.stdin)
items = d if isinstance(d, list) else d.get('items', [])
for t in items:
    if t.get('inbox_id') in ids:
        print(t['id'])"); do
      api DELETE "/v1/tasks/$id" >/dev/null && echo "  task $id (from a demo Inbox item)" || failed=1
    done
  fi
  # reverse order: tasks before their project, the project folder before the demo folder
  while IFS=$'\t' read -r kind id note; do
    case "$kind" in
      inbox) lh inbox rm "$id" >/dev/null 2>&1 || true ;; # already clarified: nothing to remove
      task) api DELETE "/v1/tasks/$id" >/dev/null 2>&1 || true ;;
      task_project) api DELETE "/v1/projects/$id" >/dev/null || failed=1 ;;
      workspace)
        # the project's own memory (the template writes a fact about inbox/ and out/)
        for f in $(lh memory list --json | python3 -c "
import json, sys
for f in json.load(sys.stdin)['facts']:
    if f.get('scope') == 'project:$id':
        print(f['id'])"); do
          lh memory erase --yes "$f" >/dev/null || failed=1
        done
        lh project rm "$id" >/dev/null || failed=1
        # the folder `create` made inside the demo folder (never anything else)
        case "$note" in
          "$DEMO_DIR"/*) rm -rf "$note" ;;
        esac
        ;;
      dir) rmdir "$id" 2>/dev/null || echo "  kept $id: it has other files" ;;
      goal) lh goals delete "$id" >/dev/null || failed=1 ;;
      reminder) lh reminders cancel "$id" >/dev/null 2>&1 || true ;; # may have gone out already
      fact) lh memory erase --yes "$id" >/dev/null || failed=1 ;;
    esac
    echo "  $kind $id  $note"
  done < <(tail -r "$MANIFEST" 2>/dev/null || tac "$MANIFEST")
  if [ "$failed" -ne 0 ]; then
    echo "some items could not be removed; the manifest stays: $MANIFEST" >&2
    exit 1
  fi
  rm -f "$MANIFEST"
  echo "== removed"
}

case "${1:-}" in
  create) create ;;
  status) status ;;
  remove) remove ;;
  *)
    echo "usage: $0 create|status|remove" >&2
    exit 2
    ;;
esac
