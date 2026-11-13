#!/usr/bin/env bash
# G3 app-shell nested session: resident lifecycle, command wiring, layer-shell quick search,
# manager activation, theme first frame / persistence, database error page, toggle latency.
# The app under test is the real `searchis` binary ($APP_BIN, release build) with
# SEARCHIS_ACCEPTANCE_PROBE=1 (lifecycle events only; never content).
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation app
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5 || fail app/driver "driver keyboard not ready: $(cat driver.log)"

# count <file> <regex>
count() { grep -cE -- "$2" "$1" 2>/dev/null || true; }
# send <args...>: forward a command to the running instance; returns the client's exit status.
send() { timeout 10 "$APP" "$@" >>client.log 2>&1; }

# KWin scripting over the private bus: close every normal Searchis toplevel (xdg_toplevel.close,
# the same request the window's close button sends).
close_manager_via_kwin() {
  local script="$WORK/close-manager.js" id
  cat >"$script" <<'JS'
for (const w of workspace.windowList()) {
  if (w.resourceClass === "io.searchis.desktop" && w.normalWindow) { w.closeWindow(); }
}
JS
  id=$(busctl --user call org.kde.KWin /Scripting org.kde.kwin.Scripting loadScript ss "$script" "searchis-close-$RANDOM" | awk '{print $2}')
  busctl --user call org.kde.KWin "/Scripting/Script$id" org.kde.kwin.Script run >/dev/null 2>&1 \
    || busctl --user call org.kde.KWin /Scripting org.kde.kwin.Scripting start >/dev/null
}

# Desktop-portal stand-in (org.freedesktop.portal.Settings color-scheme) on the private bus. Started
# before any app so the real xdg-desktop-portal is never activated here; "light" equals the default.
mkfifo portal.fifo
"$BIN/searchis-accept-portal" light <portal.fifo >portal.log 2>&1 &
PORTAL_PID=$!
exec 8>portal.fifo
check app/portal-stand-in "portal stand-in owns org.freedesktop.portal.Desktop" wait_for portal.log '^PORTAL_READY' 5
# portal <light|dark>: switch the system appearance and wait for the stand-in to emit SettingChanged.
portal() {
  local n; n=$(count portal.log '^PORTAL_SET')
  echo "$1" >&8
  for _ in $(seq 1 40); do (( $(count portal.log '^PORTAL_SET') > n )) && return 0; sleep 0.05; done
  return 1
}

# Sample data (groups, snippets incl. one sensitive, one file template) so the privacy check below
# has real content to look for.
"$SEED" sample >seed.log 2>&1 && "$SEED" onboarded >>seed.log 2>&1
seed_rc=$?
check app/seed "sample data written to the private XDG_DATA_HOME" test "$seed_rc" = 0

# ---------------------------------------------------------------- startup (background mode)
"$APP" --background >app.log 2>app.err &
APP_PID=$!
check app/startup "resident process reached ready (--background, no window)" wait_for app.log ' ready$' 15
check app/no-window-at-start "--background opens no window" \
  bash -c "! grep -qE 'manager-opened|quick-search-opened' app.log"
check app/ipc-socket "single-instance socket created (0600)" \
  bash -c '[[ -S "$XDG_RUNTIME_DIR/searchis.sock" && $(stat -c %a "$XDG_RUNTIME_DIR/searchis.sock") == 600 ]]'
line_of() { grep -nE -- "$2" "$1" | head -1 | cut -d: -f1; }
check app/startup-order "log → core → platform → gpui theme → ready (platform-started before theme before ready)" \
  test "$(line_of app.log platform-started)" -lt "$(line_of app.log 'theme palette')" -a \
  "$(line_of app.log 'theme palette')" -lt "$(line_of app.log ' ready$')"
if busctl --user status org.kde.StatusNotifierWatcher >/dev/null 2>&1; then
  note app/tray-watcher "a StatusNotifierWatcher exists on the private bus; tray-unavailable path not exercised"
else
  check app/tray-unavailable-startup "no StatusNotifierWatcher on the bus and the app still started" kill -0 "$APP_PID"
fi
check app/theme-default "default preference system resolves to botanical-light (nested KWin has no dark portal)" \
  grep -q 'theme palette=botanical-light' app.log

# ---------------------------------------------------------------- --toggle opens / closes
send --toggle; rc=$?
check app/toggle-forward "--toggle forwarded through IPC (exit $rc)" test "$rc" = 0
check app/toggle-open "quick search layer-shell window opened and rendered its first frame" \
  wait_for app.log 'quick-search-frame open=1 ' 5
sleep 0.3
send --toggle
check app/toggle-close "second --toggle destroys the quick search window" \
  wait_for app.log 'quick-search-closed by=toggle' 5

# ---------------------------------------------------------------- Esc closes the overlay
send --toggle
wait_for app.log 'quick-search-frame open=2 ' 5
sleep 0.4
echo escape >&7
check app/escape-closes "Esc inside the exclusive-keyboard overlay closes it" \
  wait_for app.log 'quick-search-closed by=escape' 5

# ---------------------------------------------------------------- latency (20 toggles after the first)
for i in $(seq 3 22); do
  send --toggle
  wait_for app.log "quick-search-frame open=$i " 5 || break
  send --toggle
  wait_for app.log "quick-search-closed by=toggle" 5
  # one close line per cycle: wait until the number of toggle-closes catches up
  for _ in $(seq 1 40); do
    (( $(count app.log 'quick-search-closed by=toggle') >= i - 1 )) && break
    sleep 0.05
  done
done
grep -E 'quick-search-frame' app.log | sed -E 's/.* open=([0-9]+) ms=([0-9.]+).*/\1 \2/' >latency.txt
first=$(awk '$1==1{print $2}' latency.txt)
awk '$1>=3{print $2}' latency.txt | sort -n >latency-rest.txt
samples=$(wc -l <latency-rest.txt)
p95=$(awk '{v[NR]=$1} END{ if (NR==0) {print "nan"; exit} i=int(0.95*NR+0.999999); if (i<1) i=1; print v[i]}' latency-rest.txt)
max=$(tail -1 latency-rest.txt)
echo "first=$first samples=$samples p95=$p95 max=$max" >latency-summary.txt
check app/latency-first "first toggle to first frame ${first} ms (≤ 500)" \
  awk -v v="${first:-9999}" 'BEGIN{exit !(v<=500)}'
check app/latency-samples "20 subsequent toggles measured (got $samples)" test "$samples" -ge 20
pass app/latency-data "first=${first} ms; subsequent (sorted) ms: $(tr '\n' ' ' <latency-rest.txt)"
check app/latency-p95 "subsequent toggles p95 ${p95} ms, max ${max} ms (p95 ≤ 100)" \
  awk -v v="${p95:-9999}" 'BEGIN{exit !(v<=100)}'

# ---------------------------------------------------------------- manager: open, activate, route
send --show-manager
check app/manager-open "--show-manager opens the manager toplevel" wait_for app.log 'manager-opened' 5
sleep 1
send --show-manager
check app/manager-activate "second --show-manager activates the existing window" \
  wait_for app.log 'manager-activated' 5
check app/manager-single "still exactly one manager window created" test "$(count app.log 'manager-opened')" = 1
send --new-snippet
check app/new-snippet-route "--new-snippet (tray 'new snippet' command) routes the existing manager to the new-snippet form" \
  wait_for app.log 'manager-route route=new-snippet' 5
send --about
check app/about-route "--about routes to settings/about" wait_for app.log 'manager-route route=settings-about' 5

# Esc leaves the settings view for the library (G6); the library's left bar has the theme button.
sleep 0.5
echo escape >&7
check app/settings-esc-back "Esc in the settings view returns to the library" \
  wait_for app.log 'manager-route route=library' 5

# ---------------------------------------------------------------- left-sidebar theme button (keyboard)
# Tab order in the library: shortcuts → theme → settings.
sleep 0.5
echo tab >&7; sleep 0.2; echo tab >&7; sleep 0.2; echo space >&7
check app/theme-toggle "left-sidebar theme button switches to ember-dark" \
  wait_for app.log 'theme palette=ember-dark' 5
"$SEED" show-theme >seed-theme.txt 2>&1
# show-theme opens the database concurrently with the running app (SQLite handles the lock).
check app/theme-persisted "toggle saved theme=dark in settings" grep -q '^THEME dark' seed-theme.txt

# ---------------------------------------------------------------- close manager, process survives
close_manager_via_kwin
check app/manager-close "manager closed through xdg_toplevel.close" wait_for app.log 'manager-closed' 5
sleep 0.5
check app/alive-after-close "process still running after the manager window closed" kill -0 "$APP_PID"
send --toggle
check app/toggle-after-close "--toggle still opens the quick search after the manager closed" \
  wait_for app.log 'quick-search-frame open=23 ' 5
send --toggle
send --show-manager
check app/manager-reopen "--show-manager creates a new manager after the old one was destroyed" \
  bash -c "for i in \$(seq 1 50); do (( \$(grep -c manager-opened app.log) >= 2 )) && exit 0; sleep 0.1; done; exit 1"

# ---------------------------------------------------------------- --quit
send --quit; rc=$?
check app/quit-forward "--quit forwarded (exit $rc)" test "$rc" = 0
wait_exit "$APP_PID" 10; status=$?
check app/quit-exit "process exited with status 0 after --quit (got $status)" test "$status" = 0
check app/quit-socket "IPC socket removed on quit" test ! -e "$XDG_RUNTIME_DIR/searchis.sock"
check app/quit-no-instance "--quit with no running instance exits 0 without starting one" \
  bash -c "timeout 5 '$APP' --quit >/dev/null 2>&1 && ! pgrep -f '^$APP' >/dev/null"

# ---------------------------------------------------------------- first frame uses the saved dark theme
"$APP" --show-manager >app2.log 2>app2.err &
APP_PID=$!
wait_for app2.log 'manager-opened' 15
check app/first-frame-dark "restart with saved dark: ember-dark applied before the first window" \
  test "$(line_of app2.log 'theme palette=ember-dark')" -lt "$(line_of app2.log manager-opened)" -a \
  "$(grep -c 'theme palette=botanical' app2.log)" = 0
send --quit
wait_exit "$APP_PID" 10 >/dev/null

# ---------------------------------------------------------------- theme "system" follows the desktop
"$SEED" theme system >>seed.log 2>&1
portal dark
"$APP" --background >app4.log 2>app4.err &
APP_PID=$!
wait_for app4.log ' ready$' 15
sleep 0.5
send --show-manager
check app/system-first-frame "system preference + dark desktop: manager first frame is ember-dark" \
  wait_for app4.log 'manager-frame palette=ember-dark' 5
portal light
check app/system-live-light "desktop switches to light: open windows switch to botanical-light live" \
  wait_for app4.log 'theme palette=botanical-light by=system' 5
send --toggle
check app/system-live-quick-search "quick search opened afterwards uses botanical-light" \
  wait_for app4.log 'quick-search-palette palette=botanical-light' 5
send --toggle
wait_for app4.log 'quick-search-closed by=toggle' 5
close_manager_via_kwin
wait_for app4.log 'manager-closed' 5
sleep 0.3
portal dark
sleep 0.5
send --toggle
check app/system-no-window-change "desktop switched while no window was open: next window opens ember-dark" \
  wait_for app4.log 'quick-search-palette palette=ember-dark' 5
send --toggle
send --quit
wait_exit "$APP_PID" 10 >/dev/null
# Cold start straight into a window while the desktop is dark (portal answer races the first window).
"$APP" --show-manager >app5.log 2>app5.err &
APP_PID=$!
wait_for app5.log 'manager-frame' 15
check app/system-cold-start "cold start with dark desktop: manager first frame is ember-dark" \
  grep -q 'manager-frame palette=ember-dark' app5.log
send --quit
wait_exit "$APP_PID" 10 >/dev/null
portal light

# ---------------------------------------------------------------- database cannot be opened
broken="$WORK/broken-data"
mkdir -p "$broken"
# The app data dir is a regular file: Repository::open cannot create it → DB_OPEN_FAILED.
: >"$broken/io.searchis.desktop"
XDG_DATA_HOME="$broken" "$APP" --show-manager >app3.log 2>app3.err &
APP_PID=$!
check app/db-error-page "manager shows the database error page (DB_OPEN_FAILED)" \
  wait_for app3.log 'manager-error-page code=DB_OPEN_FAILED' 15
send --toggle
check app/db-error-quick-search "quick search shows the same error" \
  wait_for app3.log 'quick-search-error code=DB_OPEN_FAILED' 5
sleep 0.5
check app/db-error-alive "process keeps running with the database unavailable" kill -0 "$APP_PID"
send --quit
wait_exit "$APP_PID" 10 >/dev/null

# ---------------------------------------------------------------- privacy: probe/log carry no content
check app/log-no-content "diagnostic log contains no sample text (codes only)" \
  bash -c "! grep -rqE 'nginx|pg_size|致谢|token-for' '$XDG_DATA_HOME/io.searchis.desktop/logs' 2>/dev/null"

exec 8>&-
kill "$PORTAL_PID" 2>/dev/null
exit 0
