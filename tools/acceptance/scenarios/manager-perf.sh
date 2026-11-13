#!/usr/bin/env bash
# G5a performance (NFR-PERF-02, manager list): 10,000 snippets (~2 KB bodies) in 100 groups, release build.
# Measures (a) the filter/sort pass behind every keystroke in the search field and every view switch
# (probe `manager-visible ms=`), (b) that the virtual list only renders the visible rows
# (probe `manager-list-range rendered=`), (c) selection moves through the list. 100+ samples; p50/p95/p99.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation mperf
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5 || fail mperf/driver "driver keyboard not ready: $(cat driver.log)"
count() { grep -cE -- "$2" "$1" 2>/dev/null || true; }
k() { echo "$1" >&7; }
wait_count() {
  local i
  for ((i = 0; i < ${4:-5} * 50; i++)); do
    (($(count "$1" "$2") >= $3)) && return 0
    sleep 0.02
  done
  return 1
}

"$SEED" manager-perf >seed.log 2>&1
"$SEED" onboarded >>seed.log 2>&1
check mperf/seed "10,000 snippets and 100 groups written" test "$(grep -c SEED_FAILED seed.log)" = 0
"$APP" --background >app.log 2>app.err &
APP_PID=$!
wait_for app.log ' ready$' 15
timeout 10 "$APP" --show-manager >>client.log 2>&1
check mperf/library "library of 10,000 rows loaded (100 groups)" \
  wait_for app.log 'manager-library rows=10000 all=10000 trash=0 groups=100 visible=10000' 30
sleep 1.5
line=$(last_line app.log 'manager-list-range ')
rendered=$(sed -E 's/.* rendered=([0-9]+).*/\1/' <<<"$line")
check mperf/virtualized "virtual list renders only the visible rows ($line)" \
  bash -c "[[ -n '$rendered' && '$rendered' -gt 0 && '$rendered' -le 40 ]]"

# Per-keystroke filtering: type and erase a query repeatedly, collecting `manager-visible ms=` samples.
k "chord ctrl+f"
sleep 0.4
for round in 1 2 3 4 5 6 7 8; do
  k "type perf0123"
  sleep 0.15
  for _ in 1 2 3 4 5 6 7 8 9; do k backspace; done
  sleep 0.15
done
sleep 1
grep -E 'manager-visible ' app.log | sed -E 's/.* ms=([0-9.]+).*/\1/' >filter-all.txt
# Drop the initial full list (no filter) so only keystroke-driven passes remain.
tail -n +2 filter-all.txt | sort -n >filter.txt
samples=$(wc -l <filter.txt)
p() { awk -v q="$1" '{v[NR]=$1} END{ if (NR==0) {print "nan"; exit} i=int(q*NR+0.999999); if (i<1) i=1; print v[i]}' filter.txt; }
p50=$(p 0.5); p95=$(p 0.95); p99=$(p 0.99); max=$(tail -1 filter.txt)
echo "samples=$samples p50=$p50 p95=$p95 p99=$p99 max=$max" >filter-summary.txt
check mperf/filter-samples "≥ 100 filter samples (got $samples)" test "$samples" -ge 100
pass mperf/filter-data "keystroke filter pass over 10,000 rows (ms): p50=$p50 p95=$p95 p99=$p99 max=$max"
check mperf/filter-p95 "p95 $p95 ms ≤ 50 (NFR-PERF-02)" awk -v v="${p95:-9999}" 'BEGIN{exit !(v<=50)}'
check mperf/filter-p99 "p99 $p99 ms ≤ 100 (NFR-PERF-02)" awk -v v="${p99:-9999}" 'BEGIN{exit !(v<=100)}'

# View switches over the whole library (all → pinned → recent → all …) and type filter cycles.
before=$(count app.log 'manager-visible ')
for _ in $(seq 1 21); do # 21 = 7 full cycles back to "all"
  k "chord ctrl+t"
  sleep 0.05
done
sleep 0.5
check mperf/type-filter-cycle "21 type-filter switches (7 full cycles) over 10,000 rows applied" \
  bash -c "[[ \$(grep -cE 'manager-visible ' app.log) -ge $((before + 21)) ]]"

check mperf/back-to-all "type filter back at all: full library visible" \
  bash -c "grep 'manager-visible ' app.log | tail -1 | grep -q 'type=all count=10000 '"
# Scrolling: 200 Down presses move the selection through the virtual list.
moves_before=$(count app.log 'manager-key cmd=move')
for _ in $(seq 1 200); do k down; done
wait_count app.log 'manager-key cmd=move' $((moves_before + 200)) 30
sleep 1
check mperf/scroll-moves "200 selection moves through the list ($(( $(count app.log 'manager-key cmd=move') - moves_before )) handled)" \
  test "$(( $(count app.log 'manager-key cmd=move') - moves_before ))" -ge 200
last=$(last_line app.log 'manager-list-range ')
rendered=$(sed -E 's/.* rendered=([0-9]+).*/\1/' <<<"$last")
check mperf/scroll-followed "the visible range followed the selection (start > 0)" \
  bash -c "grep 'manager-list-range ' app.log | tail -1 | grep -qvE 'start=0 '"
check mperf/scroll-virtualized "still only the visible rows after scrolling ($last)" \
  bash -c "[[ -n '$rendered' && '$rendered' -le 40 ]]"
# Memory of the resident process with the full library loaded.
rss_kb=$(awk '/VmRSS/{print $2}' "/proc/$APP_PID/status" 2>/dev/null)
pass mperf/rss "resident set with 10,000 rows loaded: ${rss_kb:-?} kB"

timeout 10 "$APP" --quit >/dev/null 2>&1
wait_exit "$APP_PID" 10 >/dev/null
exec 7>&-
exit 0
