#!/usr/bin/env bash
# G4 quick-search nested session: the real `searchis` binary (release) with SEARCHIS_ACCEPTANCE_PROBE=1.
# Covers contract 33's parity table: first character not lost, Esc returns focus, key semantics per
# item kind (Enter / Ctrl+Enter / Ctrl+digit / Shift+Enter / Ctrl+O / Ctrl+E / Ctrl+N / arrows / Ctrl+J/K),
# AC-03 (auto-paste into the previous window), AC-35 (autoPaste=false), formatted-copy read-back for
# md / xlsx / other files, FORMAT_COPY_TOO_LARGE, export copy, usage counting, AC-04 (injector
# unavailable). The probe carries action names, counts and codes only — never queries or content.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation quick
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5 || fail quick/driver "driver keyboard not ready: $(cat driver.log)"

count() { grep -cE -- "$2" "$1" 2>/dev/null || true; }
send() { timeout 10 "$APP" "$@" >>client.log 2>&1; }
# wait_count <file> <regex> <n> [timeout-s=5]: wait until at least n lines match.
wait_count() {
  local i
  for ((i = 0; i < ${4:-5} * 50; i++)); do
    (($(count "$1" "$2") >= $3)) && return 0
    sleep 0.02
  done
  return 1
}
k() { echo "$1" >&7; }
usage_of() { "$SEED" usage "$1" 2>/dev/null | awk '/^USAGE/{print $2}'; }
clip() { timeout 5 wl-paste -n "$@" 2>/dev/null; }

# Fixtures: sample data (G3) + quick-search items; exports go to a private directory.
mkdir -p fixtures exports stub
"$SEED" sample >seed.log 2>&1 && "$SEED" onboarded >>seed.log 2>&1 && "$SEED" quick "$WORK/fixtures" >>seed.log 2>&1 \
  && "$SEED" setting exportDir "\"$WORK/exports\"" >>seed.log 2>&1
check quick/seed "sample + quick-search fixtures written to the private XDG_DATA_HOME ($(tail -1 seed.log))" \
  test "$(grep -c SEED_FAILED seed.log)" = 0
# Ctrl+O must not launch a real application in the nested session: a stub xdg-open records the call.
cat >stub/xdg-open <<EOF
#!/bin/sh
echo "XDG_OPEN \$#" >>"$WORK/xdg-open.log"
EOF
chmod +x stub/xdg-open
export PATH="$WORK/stub:$PATH"

"$APP" --background >app.log 2>app.err &
APP_PID=$!
check quick/startup "resident process ready" wait_for app.log ' ready$' 15

OPENS=0
# open_qs: toggle the overlay and wait until KWin gave it keyboard focus and the initial results arrived.
open_qs() {
  local results
  results=$(count app.log 'quick-search-results ')
  OPENS=$((OPENS + 1))
  send --toggle
  wait_count app.log 'quick-search-focused ' "$OPENS" 5 && wait_count app.log 'quick-search-results ' $((results + 1)) 5
}
# query <text>: type into the overlay and wait until the results for that length arrived.
query() {
  local n
  n=$(count app.log "quick-search-query len=${#1}\$")
  k "type $1"
  wait_query_results app.log "${#1}" $((n + 1)) 5
}
# act <driver-command>: press keys and wait for the next quick-search-action line; echoes it.
# (Runs inside $(...), so it counts relative to the log instead of keeping a shell counter.)
act() {
  local n
  n=$(count app.log 'quick-search-action ')
  k "$1"
  wait_count app.log 'quick-search-action ' $((n + 1)) 8
  last_line app.log 'quick-search-action '
}
closed_count() { count app.log 'quick-search-closed '; }

# ---------------------------------------------------------------- first character + Esc returns focus
# Keys reach the overlay once KWin hands it keyboard focus (wl_keyboard.enter, probe
# quick-search-focused); earlier keys still go to the previous window. Typing starts the moment
# focus arrives, and the window must not reset what was typed (regression of the previous implementation, fix guide).
start_target target-first.out
sleep 3
send --toggle
OPENS=$((OPENS + 1))
wait_count app.log 'quick-search-focused ' 1 5
k "type ngx"
check quick/first-character "typing as soon as the overlay has focus: query length 3, nothing lost" \
  wait_count app.log 'quick-search-query len=3$' 1 5
check quick/first-character-order "query grew 1 → 2 → 3 (no reset after the window opened)" \
  bash -c "grep -E 'quick-search-query len=' app.log | head -3 | sed -E 's/.*len=//' | tr '\n' ' ' | grep -qx '1 2 3 '"
sleep 0.3
k escape
check quick/escape-closes "Esc destroys the overlay" wait_count app.log 'quick-search-closed by=escape' 1 5
sleep 0.4
k "type z"
sleep 0.3
k enter
wait_exit "$TARGET_PID" 5
check quick/escape-returns-focus "focus returned to the previous window: it received only 'z' (got '$(cat target-first.out)')" \
  test "$(cat target-first.out)" = z

# ---------------------------------------------------------------- navigation (arrows, Ctrl+J/K) and kind
open_qs
query q
sel=$(count app.log 'quick-search-selected ')
k down
wait_count app.log 'quick-search-selected ' $((sel + 1)) 3
check quick/arrow-down "Down moves the selection to index 1" \
  bash -c "last_line() { grep -E -- \"\$2\" \"\$1\" | tail -1; }; last_line app.log 'quick-search-selected ' | grep -q 'index=1 '"
k "chord ctrl+j"
wait_count app.log 'quick-search-selected ' $((sel + 2)) 3
k up
k "chord ctrl+k"
wait_count app.log 'quick-search-selected ' $((sel + 4)) 3
check quick/ctrl-j-k "Down, Ctrl+J, Up, Ctrl+K select 1 → 2 → 1 → 0" \
  bash -c "grep -E 'quick-search-selected ' app.log | tail -4 | sed -E 's/.*index=([0-9]+) .*/\1/' | tr '\n' ' ' | grep -qx '1 2 1 0 '"
for _ in 1 2 3 4 5 6 7 8 9 10; do k down; done
sleep 0.4
check quick/kind-switch "moving over text and file items reports both kinds (footer hints follow the kind)" \
  bash -c "grep -q 'quick-search-selected .*kind=file' app.log && grep -q 'quick-search-selected .*kind=text' app.log"
n=$(closed_count)
k escape
wait_count app.log 'quick-search-closed ' $((n + 1)) 5

# ---------------------------------------------------------------- Enter on a text snippet copies and closes
before=$(usage_of qhello)
open_qs
query qhello
line=$(act enter)
check quick/enter-copy "Enter on a text snippet: copied (${line#* quick-search-action })" \
  grep -qE 'action=copy-text result=copied' <<<"$line"
check quick/enter-closes "window closed after the copy" wait_count app.log 'quick-search-closed by=action' 1 5
check quick/enter-clipboard "clipboard holds the snippet text" test "$(clip)" = hello
check quick/enter-counted "usage count +1 ($before → $(usage_of qhello))" test "$(usage_of qhello)" = $((before + 1))

# ---------------------------------------------------------------- AC-03: Ctrl+Enter pastes into the previous window
wl-copy --clear 2>/dev/null
start_target target-paste.out
sleep 3
before=$(usage_of qhello)
open_qs
query qhello
line=$(act "chord ctrl+enter")
check quick/ac03-pasted "Ctrl+Enter: result=pasted (${line#* quick-search-action })" \
  grep -qE 'action=paste-text result=pasted' <<<"$line"
check quick/ac03-closed-before-paste "overlay destroyed by the paste flow before injecting" \
  wait_count app.log 'quick-search-closed by=paste' 1 5
sleep 0.4
k enter
wait_exit "$TARGET_PID" 5
check quick/ac03-target "previous window's input received 'hello' (got '$(cat target-paste.out)')" \
  test "$(cat target-paste.out)" = hello
check quick/ac03-clipboard "clipboard is 'hello'" test "$(clip)" = hello
check quick/ac03-counted-once "usageCount increased by exactly 1 ($before → $(usage_of qhello))" \
  test "$(usage_of qhello)" = $((before + 1))

# ---------------------------------------------------------------- Ctrl+1 performs the Ctrl+Enter action on row 1
start_target target-digit.out
sleep 3
open_qs
query qhello
line=$(act "chord ctrl+1")
check quick/ctrl-digit "Ctrl+1 on a text snippet pastes row 1 (${line#* quick-search-action })" \
  grep -qE 'action=paste-text result=pasted' <<<"$line"
sleep 0.5
k enter
wait_exit "$TARGET_PID" 5
check quick/ctrl-digit-target "previous window received 'hello' (got '$(cat target-digit.out)')" \
  test "$(cat target-digit.out)" = hello

# ---------------------------------------------------------------- AC-35: autoPaste=false degrades to copy + notice
"$SEED" setting autoPaste false >>seed.log 2>&1
start_target target-off.out
sleep 3
before=$(usage_of qhello)
open_qs
query qhello
notices=$(count app.log 'quick-search-notice ')
line=$(act "chord ctrl+enter")
check quick/ac35-copied "autoPaste=false: Ctrl+Enter only copies (${line#* quick-search-action })" \
  grep -qE 'action=paste-text result=copied' <<<"$line"
check quick/ac35-notice "notice “自动粘贴已在设置中关闭” shown before closing" \
  wait_count app.log 'quick-search-notice ' $((notices + 1)) 3
check quick/ac35-closes "window closes after the notice" wait_count app.log 'quick-search-closed by=notice' 1 5
sleep 0.4
k enter
wait_exit "$TARGET_PID" 5
check quick/ac35-no-ctrl-v "no Ctrl+V was sent: previous window stayed empty (got '$(cat target-off.out)')" \
  test -z "$(cat target-off.out)"
check quick/ac35-counted "copy still counted ($before → $(usage_of qhello))" test "$(usage_of qhello)" = $((before + 1))
"$SEED" setting autoPaste true >>seed.log 2>&1

# ---------------------------------------------------------------- formatted copy read-back (md / xlsx / other)
format_copy() { # <key> <name>
  local before line
  before=$(usage_of "$1")
  open_qs
  query "$1"
  line=$(act enter)
  check "quick/format-$2" "Enter on the $2 template: formatted copy (${line#* quick-search-action })" \
    grep -qE 'action=format-copy result=copied' <<<"$line"
  timeout 5 wl-paste --list-types >"types-$2.txt" 2>/dev/null
  check "quick/format-$2-counted" "counted once ($before → $(usage_of "$1"))" test "$(usage_of "$1")" = $((before + 1))
}
format_copy qmd md
for mime in text/html text/plain 'text/plain;charset=utf-8'; do
  check "quick/format-md-$mime" "md offers $mime" grep -qxF "$mime" types-md.txt
done
check quick/format-md-html "md text/html is the converted table (contains <table>)" \
  bash -c "timeout 5 wl-paste -n -t text/html | grep -q '<table>'"
format_copy qxlsx xlsx
for mime in 'XML Spreadsheet' text/html text/plain; do
  check "quick/format-xlsx-$mime" "xlsx offers $mime" grep -qxF "$mime" types-xlsx.txt
done
check quick/format-xlsx-tsv "xlsx text/plain is the TSV grid" bash -c "timeout 5 wl-paste -n -t text/plain | head -1 | grep -qP '^r1c1\tr1c2\tr1c3'"
format_copy qpdf pdf
check quick/format-pdf-uri "other file offers text/uri-list" grep -qxF text/uri-list types-pdf.txt
check quick/format-pdf-path "text/uri-list points at the template file" \
  bash -c "timeout 5 wl-paste -n -t text/uri-list | grep -q '^file://.*/templates/qpdf.pdf'"

# ---------------------------------------------------------------- FORMAT_COPY_TOO_LARGE keeps the window
before=$(usage_of qbig)
open_qs
query qbig
n=$(closed_count)
line=$(act enter)
check quick/too-large "xlsx over 50,000 cells: FORMAT_COPY_TOO_LARGE (${line#* quick-search-action })" \
  grep -qE 'result=error code=FORMAT_COPY_TOO_LARGE' <<<"$line"
sleep 1.3
check quick/too-large-stays "window stays open with the error" test "$(closed_count)" = "$n"
check quick/too-large-not-counted "usage unchanged ($before → $(usage_of qbig))" test "$(usage_of qbig)" = "$before"
k escape
wait_count app.log 'quick-search-closed ' $((n + 1)) 5

# ---------------------------------------------------------------- Shift+Enter exports a copy; window stays open
before=$(usage_of qxlsx)
open_qs
query qxlsx
n=$(closed_count)
line=$(act "chord shift+enter")
check quick/export "Shift+Enter exports (${line#* quick-search-action })" \
  grep -qE 'action=export result=exported counted=true' <<<"$line"
sleep 1.3
check quick/export-stays-open "window stays open showing the path" test "$(closed_count)" = "$n"
check quick/export-file "export directory has qxlsx_$(date +%F).xlsx" test -f "exports/qxlsx_$(date +%F).xlsx"
check quick/export-counted "export counted once ($before → $(usage_of qxlsx))" test "$(usage_of qxlsx)" = $((before + 1))
line=$(act "chord shift+enter")
check quick/export-no-overwrite "second export gets ' (2)' and does not overwrite" \
  test -f "exports/qxlsx_$(date +%F) (2).xlsx"
k escape
wait_count app.log 'quick-search-closed ' $((n + 1)) 5

# ---------------------------------------------------------------- Shift+Enter / Ctrl+O are no-ops on text snippets
open_qs
query qhello
a=$(count app.log 'quick-search-action ')
n=$(closed_count)
k "chord shift+enter"
k "chord ctrl+o"
sleep 0.6
check quick/text-no-export-open "Shift+Enter and Ctrl+O do nothing on a text snippet" \
  test "$(count app.log 'quick-search-action ')" = "$a"
k escape
wait_count app.log 'quick-search-closed ' $((n + 1)) 5

# ---------------------------------------------------------------- Ctrl+O opens a file template (not counted)
before=$(usage_of qpdf)
open_qs
query qpdf
n=$(count app.log 'quick-search-closed by=action')
line=$(act "chord ctrl+o")
check quick/open "Ctrl+O opens with the default application (${line#* quick-search-action })" \
  grep -qE 'action=open result=opened' <<<"$line"
check quick/open-xdg "xdg-open called once with one argument" bash -c "grep -qx 'XDG_OPEN 1' '$WORK/xdg-open.log'"
check quick/open-closes "window closed after opening" wait_count app.log 'quick-search-closed by=action' $((n + 1)) 5
check quick/open-not-counted "open is not counted ($before → $(usage_of qpdf))" test "$(usage_of qpdf)" = "$before"

# ---------------------------------------------------------------- Ctrl+E edit / Ctrl+N new from query
open_qs
query qhello
k "chord ctrl+e"
check quick/edit "Ctrl+E closes the overlay and asks the manager to edit the item" \
  bash -c "for i in \$(seq 1 100); do grep -q 'manager-request kind=edit' app.log && grep -q 'quick-search-closed by=edit' app.log && exit 0; sleep 0.05; done; exit 1"
open_qs
query zzznomatch
check quick/empty-state "no results for an unknown query (empty state with the create action)" \
  bash -c "grep -E 'quick-search-results ' app.log | tail -1 | grep -q 'shown=0 total=0'"
a=$(count app.log 'quick-search-action ')
k enter
k "chord ctrl+enter"
k "chord ctrl+1"
sleep 0.5
check quick/empty-no-write "Enter / Ctrl+Enter / Ctrl+1 do nothing without results" \
  test "$(count app.log 'quick-search-action ')" = "$a"
k "chord ctrl+n"
check quick/new-from-query "Ctrl+N opens the manager's new-snippet form with the normalized key prefilled" \
  bash -c "for i in \$(seq 1 100); do grep -q 'manager-request kind=new-snippet prefill=true' app.log && exit 0; sleep 0.05; done; exit 1"

# ---------------------------------------------------------------- AC-04: injector unavailable → copy + capability notice
send --quit
wait_exit "$APP_PID" 10 >/dev/null
SEARCHIS_ACCEPTANCE_NO_INJECTOR=1 "$APP" --background >app-noinject.log 2>app-noinject.err &
APP_PID=$!
wait_for app-noinject.log ' ready$' 15
start_target target-noinject.out
sleep 3
before=$(usage_of qhello)
send --toggle
wait_for app-noinject.log 'quick-search-focused ' 5 && wait_for app-noinject.log 'quick-search-results ' 5
k "type qhello"
wait_query_results app-noinject.log 6 1 5
k "chord ctrl+enter"
wait_for app-noinject.log 'quick-search-action ' 8
line=$(last_line app-noinject.log 'quick-search-action ')
check quick/ac04-degraded "Ctrl+Enter without injector: degraded X11_AUTOMATION_UNAVAILABLE (${line#* quick-search-action })" \
  grep -qE 'action=paste-text result=degraded .*code=X11_AUTOMATION_UNAVAILABLE' <<<"$line"
check quick/ac04-notice "capability notice shown in the overlay, then it closes" \
  bash -c "grep -q 'quick-search-notice ' app-noinject.log && for i in \$(seq 1 60); do grep -q 'quick-search-closed by=notice' app-noinject.log && exit 0; sleep 0.05; done; exit 1"
check quick/ac04-clipboard "text written to the clipboard" test "$(clip)" = hello
sleep 0.4
k enter
wait_exit "$TARGET_PID" 5
check quick/ac04-no-ctrl-v "no Ctrl+V sent (previous window empty, got '$(cat target-noinject.out)')" \
  test -z "$(cat target-noinject.out)"
check quick/ac04-counted "usage +1 ($before → $(usage_of qhello))" test "$(usage_of qhello)" = $((before + 1))
send --quit
wait_exit "$APP_PID" 10 >/dev/null

# ---------------------------------------------------------------- focus latency (data for the first-character note)
grep -E 'quick-search-frame ' app.log | sed -E 's/.*open=([0-9]+) ms=([0-9.]+).*/\1 \2/' >frames.txt
grep -E 'quick-search-focused ' app.log | sed -E 's/.*open=([0-9]+) ms=([0-9.]+).*/\1 \2/' >focus.txt
gaps=$(join frames.txt focus.txt | awk '{printf "%.1f ", $3-$2}')
pass quick/focus-after-frame-data "toggle→first frame vs toggle→keyboard focus, gap per open (ms): $gaps"

# ---------------------------------------------------------------- privacy
check quick/probe-no-content "probe output never contains queries or snippet text" \
  bash -c "! grep -hE 'qhello|ngx|zzznomatch|hello|nginx' app.log app-noinject.log | grep -q PROBE"
check quick/log-no-content "diagnostic log contains codes only (no query, title or content)" \
  bash -c "! grep -rqE 'qhello|zzznomatch|hello|粘贴验收|qmd|qpdf' '$XDG_DATA_HOME/io.searchis.desktop/logs' 2>/dev/null"

exec 7>&-
exit 0
