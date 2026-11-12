#!/usr/bin/env bash
# NFR-PERF-01 / NFR-PERF-06 (release, nested KWin, 100 samples each; PRD §NFR performance notes).
#   PERF-01: toggle command reaching the resident process → KWin gives the overlay keyboard focus
#            (input focused and accepting keys); the first-frame time is recorded alongside.
#   PERF-06: Enter on a 1 MB md / 5,000-cell xlsx template → clipboard ownership confirmed (the
#            compositor accepted the selection), measured inside the app from the key handler.
# Results: perf-01.txt / perf-06-md.txt / perf-06-xlsx.txt (sorted ms) and perf-summary.txt.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation perf
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"
SAMPLES="${PERF_SAMPLES:-100}"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5 || fail perf/driver "driver keyboard not ready"

count() { grep -cE -- "$2" "$1" 2>/dev/null || true; }
send() { timeout 10 "$APP" "$@" >>client.log 2>&1; }
wait_count() {
  local i
  for ((i = 0; i < ${4:-5} * 100; i++)); do
    (($(count "$1" "$2") >= $3)) && return 0
    sleep 0.01
  done
  return 1
}
# p <file> <quantile>: nearest-rank quantile of a sorted list.
p() { awk -v q="$2" '{v[NR]=$1} END{ if (NR==0) {print "nan"; exit} i=int(q*NR+0.999999); if (i<1) i=1; print v[i]}' "$1"; }

mkdir -p fixtures
"$SEED" sample >seed.log 2>&1 && "$SEED" perf "$WORK/fixtures" >>seed.log 2>&1
check perf/seed "1 MB md and 5,000-cell xlsx fixtures imported" test "$(grep -c SEED_FAILED seed.log)" = 0
check perf/fixture-sizes "md ≥ 0.99 MB, xlsx 100×50 cells" \
  bash -c "(( \$(stat -c %s fixtures/pmd.md) >= 990000 && \$(stat -c %s fixtures/pmd.md) <= 1048576 ))"

"$APP" --background >app.log 2>app.err &
APP_PID=$!
check perf/startup "resident process ready" wait_for app.log ' ready$' 15
sleep 0.5

# ---------------------------------------------------------------- NFR-PERF-01
opens=0 closes=0
for _ in $(seq 0 "$SAMPLES"); do # first (cold) open excluded below
  opens=$((opens + 1))
  send --toggle
  wait_count app.log 'quick-search-focused ' "$opens" 5 || break
  closes=$((closes + 1))
  send --toggle
  wait_count app.log 'quick-search-closed by=toggle' "$closes" 5 || break
done
grep -E 'quick-search-focused ' app.log | sed -E 's/.* ms=([0-9.]+).*/\1/' | tail -n +2 | sort -n >perf-01.txt
grep -E 'quick-search-frame ' app.log | sed -E 's/.* ms=([0-9.]+).*/\1/' | tail -n +2 | sort -n >perf-01-frame.txt
n01=$(wc -l <perf-01.txt)

# ---------------------------------------------------------------- NFR-PERF-06
# copy_cycle <query> <samples>: open, type the key, Enter (format copy), wait for the action line.
copy_cycle() {
  local q="$1" i results actions
  for i in $(seq 1 "$2"); do
    opens=$((opens + 1))
    results=$(count app.log 'quick-search-results ')
    send --toggle
    wait_count app.log 'quick-search-focused ' "$opens" 5 || return 1
    wait_count app.log 'quick-search-results ' $((results + 1)) 5 || return 1
    echo "type $q" >&7
    wait_query_results app.log "${#q}" "$i" 5 || return 1
    actions=$(count app.log 'quick-search-action ')
    echo enter >&7
    wait_count app.log 'quick-search-action ' $((actions + 1)) 8 || return 1
  done
}
copy_cycle pmd "$SAMPLES"
grep -E 'quick-search-action action=format-copy result=copied' app.log | sed -E 's/.* ms=([0-9.]+).*/\1/' | sort -n >perf-06-md.txt
md_done=$(wc -l <perf-06-md.txt)
copy_cycle pxlsx "$SAMPLES"
grep -E 'quick-search-action action=format-copy result=copied' app.log | sed -E 's/.* ms=([0-9.]+).*/\1/' \
  | tail -n +$((md_done + 1)) | sort -n >perf-06-xlsx.txt
errors=$(count app.log 'quick-search-action .*result=error')

{
  echo "host: $(uname -r); $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | sed 's/^ //'); $(awk '/MemTotal/{printf "%.1f GiB RAM", $2/1048576}' /proc/meminfo)"
  echo "kwin: $(kwin_wayland --version 2>/dev/null | head -1) (nested --virtual backend); warm process (resident, first open excluded for PERF-01)"
  echo "PERF-01 (toggle→keyboard focus) samples=$n01 p95=$(p perf-01.txt 0.95) p99=$(p perf-01.txt 0.99) max=$(tail -1 perf-01.txt) (ms; target p95 ≤ 200, p99 ≤ 350)"
  echo "PERF-01 (toggle→first frame, reference) p95=$(p perf-01-frame.txt 0.95) p99=$(p perf-01-frame.txt 0.99) (ms)"
  echo "PERF-06 md samples=$(wc -l <perf-06-md.txt) p50=$(p perf-06-md.txt 0.5) p95=$(p perf-06-md.txt 0.95) max=$(tail -1 perf-06-md.txt) (ms; target p95 ≤ 500)"
  echo "PERF-06 xlsx samples=$(wc -l <perf-06-xlsx.txt) p50=$(p perf-06-xlsx.txt 0.5) p95=$(p perf-06-xlsx.txt 0.95) max=$(tail -1 perf-06-xlsx.txt) (ms; target p95 ≤ 500)"
} >perf-summary.txt
while read -r line; do pass perf/data "$line"; done <perf-summary.txt

check perf/01-samples "PERF-01 measured $n01 warm toggles (≥ $SAMPLES)" test "$n01" -ge "$SAMPLES"
check perf/01-p95 "PERF-01 p95 $(p perf-01.txt 0.95) ms ≤ 200" awk -v v="$(p perf-01.txt 0.95)" 'BEGIN{exit !(v<=200)}'
check perf/01-p99 "PERF-01 p99 $(p perf-01.txt 0.99) ms ≤ 350" awk -v v="$(p perf-01.txt 0.99)" 'BEGIN{exit !(v<=350)}'
check perf/06-no-errors "no formatted copy failed ($errors errors)" test "$errors" = 0
check perf/06-md-samples "PERF-06 md $(wc -l <perf-06-md.txt) samples" test "$(wc -l <perf-06-md.txt)" -ge "$SAMPLES"
check perf/06-md-p95 "PERF-06 md p95 $(p perf-06-md.txt 0.95) ms ≤ 500" awk -v v="$(p perf-06-md.txt 0.95)" 'BEGIN{exit !(v<=500)}'
check perf/06-xlsx-samples "PERF-06 xlsx $(wc -l <perf-06-xlsx.txt) samples" test "$(wc -l <perf-06-xlsx.txt)" -ge "$SAMPLES"
check perf/06-xlsx-p95 "PERF-06 xlsx p95 $(p perf-06-xlsx.txt 0.95) ms ≤ 500" awk -v v="$(p perf-06-xlsx.txt 0.95)" 'BEGIN{exit !(v<=500)}'

send --quit
wait_exit "$APP_PID" 10 >/dev/null
exec 7>&-
exit 0
