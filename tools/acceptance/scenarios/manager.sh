#!/usr/bin/env bash
# G5a manager-window nested session: the real `searchis` binary (release) with SEARCHIS_ACCEPTANCE_PROBE=1.
# Covers contract 34's parity table: left bar views (all / pinned / recent / group tree / ungrouped / tags /
# trash), type filter, manager search (key / title / body incl. sensitive), keyboard operation
# (list navigation, Ctrl+F / Ctrl+N / Ctrl+[ ] / Ctrl+1..4 / Delete / Ctrl+R, Alt+O, Esc), trash lifecycle
# (move, restore, purge with confirmation, empty with confirmation), Ctrl+E from the quick search, and
# the sensitive-body privacy of probe output and logs. Probe lines carry view names, counts, codes and
# timings only — never queries, titles, group/tag names or snippet bodies.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation manager
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5 || fail manager/driver "driver keyboard not ready: $(cat driver.log)"

count() { grep -cE -- "$2" "$1" 2>/dev/null || true; }
send() { timeout 10 "$APP" "$@" >>client.log 2>&1; }
k() { echo "$1" >&7; }
# wait_count <file> <regex> <n> [timeout-s=5]: wait until at least n lines match.
wait_count() {
  local i
  for ((i = 0; i < ${4:-5} * 50; i++)); do
    (($(count "$1" "$2") >= $3)) && return 0
    sleep 0.02
  done
  return 1
}
# press <driver-command> <probe-regex>: send keys and wait for one more matching probe line.
press() {
  local n
  n=$(count app.log "$2")
  k "$1"
  wait_count app.log "$2" $((n + 1)) 5
}
last() { last_line app.log "$1"; }

"$SEED" manager >seed.log 2>&1
"$SEED" onboarded >>seed.log 2>&1
check manager/seed "manager fixtures written (groups, tags, pinned, sensitive, md template, 2 trashed)" \
  test "$(grep -c SEED_FAILED seed.log)" = 0

"$APP" --background >app.log 2>app.err &
APP_PID=$!
check manager/startup "resident process ready" wait_for app.log ' ready$' 15
send --show-manager
check manager/open "manager window opened" wait_for app.log 'manager-frame ' 8
check manager/library-loaded "left bar counts: 10 rows, 8 active, 2 trashed, 3 groups, 8 visible" \
  wait_for app.log 'manager-library rows=10 all=8 trash=2 groups=3 visible=8' 8
check manager/scan-on-open "template directory scanned when the window opens (no unexpected changes)" \
  wait_for app.log 'manager-scan added=0 updated=0 missing=0' 8
check manager/first-selected "first list row selected on load" wait_for app.log 'manager-selected ' 3
sleep 0.5

# ---------------------------------------------------------------- list navigation (window focus, no text field)
press down 'manager-selected '
check manager/key-down "Down moves the selection (cmd=move)" wait_for app.log 'manager-key cmd=move' 3
press "chord ctrl+j" 'manager-key cmd=move'
press "chord ctrl+k" 'manager-key cmd=move'
check manager/key-ctrl-jk "Ctrl+J / Ctrl+K move the selection" test "$(count app.log 'manager-key cmd=move')" -ge 3

# ---------------------------------------------------------------- search (Ctrl+F focuses the field)
press "chord ctrl+f" 'manager-key cmd=focus-search'
check manager/search-focus "Ctrl+F focuses the search field" wait_for app.log 'manager-key cmd=focus-search' 3
k "type ngx"
check manager/search-key "search by Key substring: 2 matches" \
  wait_for app.log 'manager-visible view=all type=all count=2 ' 5
k escape
check manager/search-esc-clears "Esc clears the query: back to 8 rows" \
  bash -c "for i in \$(seq 1 100); do [[ \$(grep -c 'manager-visible view=all type=all count=8 ' app.log) -ge 2 ]] && exit 0; sleep 0.05; done; exit 1"
k "type secret"
check manager/search-sensitive-body "body match finds the sensitive snippet (1 row) without showing the body" \
  wait_for app.log 'manager-visible view=all type=all count=1 ' 5
k escape
sleep 0.3
k escape
sleep 0.3

# ---------------------------------------------------------------- views
press "chord ctrl+2" 'manager-view view=pinned'
check manager/view-pinned "Ctrl+2 pinned view: 1 row" wait_for app.log 'manager-visible view=pinned type=all count=1 ' 3
press "chord ctrl+3" 'manager-view view=recent'
check manager/view-recent "Ctrl+3 recent view: 1 used snippet" wait_for app.log 'manager-visible view=recent type=all count=1 ' 3
press "chord ctrl+1" 'manager-view view=all'
press "chord ctrl+t" 'manager-key cmd=cycle-type'
check manager/type-text "Ctrl+T text filter: 7 text snippets (8 active minus the md template)" wait_for app.log 'manager-visible view=all type=text count=7 ' 3
press "chord ctrl+t" 'manager-key cmd=cycle-type'
check manager/type-file "Ctrl+T file filter: the md template only" wait_for app.log 'manager-visible view=all type=file count=1 ' 3
press "chord ctrl+t" 'manager-key cmd=cycle-type'
wait_for app.log 'manager-visible view=all type=all count=8 ' 3
# Group tree: all, pinned, recent, 行政, 运维, nginx (6 steps from "all").
for _ in 1 2 3 4 5 6; do press "chord ctrl+rbracket" 'manager-view '; done
check manager/group-filter "stepping to the nested group shows its 2 snippets (group view)" \
  bash -c "grep 'manager-visible view=group ' app.log | tail -1 | grep -q 'count=2 '"
press "chord ctrl+rbracket" 'manager-view view=ungrouped'
check manager/view-ungrouped "ungrouped view: loose-one, pin-me, pw, weekly template" \
  wait_for app.log 'manager-visible view=ungrouped type=all count=4 ' 3
press "chord ctrl+rbracket" 'manager-view view=tag'
check manager/view-tag "tag view lists its snippets" wait_for app.log 'manager-visible view=tag type=all count=1 ' 3
press "chord ctrl+1" 'manager-view view=all'

# ---------------------------------------------------------------- trash lifecycle
press "chord ctrl+4" 'manager-view view=trash'
check manager/view-trash "Ctrl+4 trash view lists the 2 trashed snippets" \
  wait_for app.log 'manager-visible view=trash type=all count=2 ' 3
press "chord ctrl+r" 'manager-trash op=restore'
check manager/restore "Ctrl+R restores the selected trashed snippet" wait_for app.log 'manager-trash op=restore result=ok' 5
check manager/restore-reload "library reloaded: 9 active, 1 trashed" wait_for app.log 'manager-library .*all=9 trash=1 ' 5
# Delete in the trash view asks for confirmation first (FR-MGT-04); Esc cancels without changing anything.
n=$(count app.log 'manager-dialog kind=purge')
k delete
wait_count app.log 'manager-dialog kind=purge' $((n + 1)) 5
check manager/purge-confirm "Delete in trash opens the purge confirmation" test "$(count app.log 'manager-dialog kind=purge')" -gt "$n"
sleep 0.5
k escape
sleep 0.5
check manager/purge-cancel "Esc cancels: nothing purged" bash -c "! grep -q 'manager-trash op=purge' app.log"
k delete
wait_count app.log 'manager-dialog kind=purge' $((n + 2)) 5
sleep 0.6
k enter
check manager/purge-confirmed "Enter confirms: the trashed snippet is permanently deleted" \
  wait_for app.log 'manager-trash op=purge result=ok' 5
check manager/purge-reload "library reloaded: 9 active, 0 trashed" wait_for app.log 'manager-library .*all=9 trash=0 ' 5
# Move to trash from the list (Delete outside the trash view), then empty the trash with confirmation.
press "chord ctrl+1" 'manager-view view=all'
sleep 0.3
press delete 'manager-trash op=move'
check manager/move-to-trash "Delete in a normal view moves the selection to the trash" \
  wait_for app.log 'manager-trash op=move result=ok' 5
check manager/move-reload "library reloaded: 8 active, 1 trashed" wait_for app.log 'manager-library .*all=8 trash=1 ' 5
press "chord ctrl+4" 'manager-view view=trash'
n=$(count app.log 'manager-dialog kind=empty')
k "chord ctrl+shift+delete"
check manager/empty-confirm "Ctrl+Shift+Delete asks to empty the trash, showing the count" \
  wait_for app.log 'manager-dialog kind=empty count=1' 5
sleep 0.6
k enter
check manager/empty-confirmed "Enter confirms: trash emptied" wait_for app.log 'manager-trash op=empty result=ok' 5
check manager/empty-reload "library reloaded: 0 trashed" wait_for app.log 'manager-library .*trash=0 ' 5
press "chord ctrl+1" 'manager-view view=all'
# gpui's dialog layer restores the previous focus when its exit transition ends (~250 ms).
sleep 0.8

# ---------------------------------------------------------------- new snippet form (Ctrl+N), shortcuts, Alt+O
press "chord ctrl+n" 'manager-new-form'
check manager/new-form "Ctrl+N opens the new-snippet form on the right" wait_for app.log 'manager-route route=new-snippet' 3
sleep 0.3
k "type abc"
check manager/new-form-focus "focus is in the first input (Key): typing reaches it" \
  wait_for app.log 'manager-form-input field=key len=3' 3
n=$(count app.log 'manager-route route=library')
# G5b: the form now has unsaved input, so Esc asks before discarding it (unsaved-leave confirmation).
k escape
check manager/new-form-esc-confirm "Esc on the typed-into form asks before discarding" \
  wait_for app.log 'manager-dialog kind=unsaved' 3
sleep 0.5
k enter
check manager/new-form-esc "confirming closes the form and returns to the library" \
  wait_count app.log 'manager-route route=library' $((n + 1)) 3
sleep 0.8
press "chord ctrl+slash" 'dialog kind=shortcuts'
check manager/shortcuts "Ctrl+/ opens the shortcut dialog (7 groups, 26 manager bindings + quick-search bindings)" \
  wait_for app.log 'dialog kind=shortcuts groups=7 items=' 3
sleep 0.5
k escape
# gpui's dialog layer restores the previous focus when its exit transition ends (~250 ms).
sleep 0.8
k "chord alt+o"
check manager/alt-o "Alt+O in the manager summons the quick search" \
  wait_for app.log 'quick-search-focused ' 6
k escape
check manager/alt-o-close "Esc closes the overlay again" wait_for app.log 'quick-search-closed by=escape' 5

# ---------------------------------------------------------------- Ctrl+E from the quick search selects the item here
send --toggle
wait_for app.log 'quick-search-focused ' 6
n=$(count app.log 'quick-search-query ')
k "type ngx"
wait_for app.log 'quick-search-query len=3' 5
sleep 0.5
k "chord ctrl+e"
check manager/edit-request "Ctrl+E from the quick search: manager receives the edit request and selects the item" \
  wait_for app.log 'manager-edit-target found=true' 6
check manager/edit-request-kind "request kind=edit" wait_for app.log 'manager-request kind=edit prefill=false' 3

# ---------------------------------------------------------------- close the window: the process stays resident
send --quit
wait_exit "$APP_PID" 10
rc=$?
check manager/quit "clean quit (exit status $rc)" test "$rc" = 0

# ---------------------------------------------------------------- privacy
check manager/probe-no-content "probe output carries no body, title, key, group or tag text" \
  bash -c "! grep -E 'body-sentinel|sentinel|secret|nginx|ngx|运维|行政|weekly|周报|pw|trash-' app.log | grep -q PROBE"
check manager/log-no-content "diagnostic log carries codes only" \
  bash -c "! grep -rqE 'body-sentinel|secret-token|nginx|ngx-|运维|行政|周报|weekly' '$XDG_DATA_HOME/io.searchis.desktop/logs' 2>/dev/null"
check manager/stderr-clean "no panics or errors on stderr" bash -c "! grep -qiE 'panic|error' app.err"

exec 7>&-
exit 0
