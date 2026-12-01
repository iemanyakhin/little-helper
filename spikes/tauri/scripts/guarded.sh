#!/bin/sh
# Run a heavy command under /usr/bin/time -l with a swap/memory watchdog (8 GB Mac).
# Usage: scripts/guarded.sh <label> <cmd...>
# Kills the command if swap used > SWAP_MAX_MB (default 2700) or free memory < FREE_MIN_PCT (default 15).
set -u
label=$1; shift
SWAP_MAX_MB=${SWAP_MAX_MB:-2700}
FREE_MIN_PCT=${FREE_MIN_PCT:-15}
export CARGO_BUILD_JOBS=2
log=/tmp/lh-tauri-$label.log
start=$(date +%s)
/usr/bin/time -l "$@" >"$log" 2>&1 &
pid=$!
peak_swap=0
peak_tree=0
while kill -0 $pid 2>/dev/null; do
  swap=$(sysctl -n vm.swapusage | sed -E 's/.*used = ([0-9]+)\..*/\1/')
  free=$(memory_pressure | sed -nE 's/.*free percentage: ([0-9]+)%.*/\1/p')
  [ "$swap" -gt "$peak_swap" ] && peak_swap=$swap
  tree=$(ps -axo rss=,comm= | awk '/rustc|cargo|cc$|ld$|clang/ {s+=$1} END {print int(s/1024)}')
  [ "$tree" -gt "$peak_tree" ] && peak_tree=$tree
  if [ "$swap" -gt "$SWAP_MAX_MB" ] || [ "$free" -lt "$FREE_MIN_PCT" ]; then
    echo "WATCHDOG: swap=${swap}MB free=${free}% -> killing $label" | tee -a "$log"
    pkill -P $pid; kill $pid; pkill -f rustc
    break
  fi
  sleep 5
done
wait $pid; rc=$?
echo "== $label rc=$rc wall=$(( $(date +%s) - start ))s peak_swap=${peak_swap}MB peak_build_tree_rss=${peak_tree}MB"
grep -E "real|maximum resident|peak memory footprint" "$log" | tail -3
tail -5 "$log" | grep -vE "^ +[0-9]+ " || true
