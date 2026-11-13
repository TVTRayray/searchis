#!/usr/bin/env bash
# G6 settings view with real KGlobalAccel (nested KWin started WITHOUT --no-global-shortcuts, private bus and private
# XDG_CONFIG_HOME): the global shortcut input registers a new combination, a conflict with another component keeps the
# old one effective (SHORTCUT_CONFLICT; the key press still opens the quick search), and the new combination works
# through the KWin input pipeline while the replaced one no longer does.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation settings-shortcut
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5 || fail settings-shortcut/driver "driver keyboard not ready"
count() { grep -cE -- "$2" "$1" 2>/dev/null || true; }
k() { echo "$1" >&7; }
send() { timeout 10 "$APP" "$@" >>client.log 2>&1; }
setting() { "$SEED" show-settings 2>&1 | sed -E 's/.*[ ]'"$1"'=([^ ]*).*/\1/'; }

for i in $(seq 1 100); do
  busctl --user status org.kde.kglobalaccel >/dev/null 2>&1 && break
  sleep 0.05
done
"$SEED" sample >seed.log 2>&1 && "$SEED" onboarded >>seed.log 2>&1
"$BIN/searchis-accept-probe" hold-shortcut Ctrl+Alt+J 120 >hold.log 2>&1 &
HOLD_PID=$!
check settings-shortcut/holder "another component holds Ctrl+Alt+J" wait_for hold.log '^HOLD_SET ok' 10

"$APP" --background >app.log 2>app.err &
APP_PID=$!
check settings-shortcut/startup "resident process ready" wait_for app.log ' ready$' 15
check settings-shortcut/registered "Alt+O registered through KGlobalAccel at startup" wait_for app.log 'platform kglobalaccel=ok' 10
sleep 0.5
# The registered shortcut works through KWin: Alt+O opens the quick search, Esc closes it.
k "chord alt+o"
check settings-shortcut/alt-o-opens "Alt+O (fake_input keyboard) opens the quick search" wait_for app.log 'quick-search-frame open=1 ' 8
sleep 0.4
k escape
wait_for app.log 'quick-search-closed by=escape' 5
sleep 0.4

send --settings
wait_for app.log 'settings-opened section=shortcuts' 8
sleep 0.5
k tab; sleep 0.2
k "chord ctrl+a"
k "type Ctrl+Alt+J"
k enter
check settings-shortcut/conflict "taking a combination held by another component is refused (SHORTCUT_CONFLICT)" \
  wait_for app.log 'settings-shortcut result=SHORTCUT_CONFLICT' 8
check settings-shortcut/conflict-kept "the saved shortcut is still Alt+O" test "$(setting shortcut)" = "Alt+O"
sleep 0.6
# The old shortcut must still be effective after the failed change.
k escape; sleep 0.3
k "chord alt+o"
check settings-shortcut/old-still-works "Alt+O still opens the quick search after the failed change" \
  wait_for app.log 'quick-search-frame open=2 ' 8
sleep 0.4
k escape
wait_for app.log 'quick-search-closed by=escape' 5
sleep 0.4

# Valid change: Ctrl+Alt+K.
send --settings
sleep 0.8
k tab; sleep 0.2
k "chord ctrl+a"
k "type Ctrl+Alt+K"
k enter
check settings-shortcut/change "Ctrl+Alt+K registered and saved" wait_for app.log 'settings-shortcut result=ok' 8
check settings-shortcut/change-saved "the new shortcut is stored in the settings" test "$(setting shortcut)" = "Ctrl+Alt+K"
sleep 0.6
k escape; sleep 0.3
k "chord ctrl+alt+k"
check settings-shortcut/new-works "the new Ctrl+Alt+K opens the quick search" wait_for app.log 'quick-search-frame open=3 ' 8
sleep 0.4
k escape
wait_for app.log 'quick-search-closed by=escape' 5
# (The manager window has its own Alt+O binding, so "old shortcut gone" is read from KGlobalAccel's own record.)
sleep 1.2
check settings-shortcut/old-gone "KGlobalAccel's record holds Ctrl+Alt+K for toggle_picker and no longer Alt+O" \
  bash -c 'grep -q "^toggle_picker=Ctrl+Alt+K," "$XDG_CONFIG_HOME"/kglobalshortcutsrc && ! grep -q "^toggle_picker=Alt+O" "$XDG_CONFIG_HOME"/kglobalshortcutsrc'
check settings-shortcut/config-private "shortcut persisted only in the private XDG_CONFIG_HOME" \
  bash -c 'sleep 1; grep -rqs "toggle_picker" "$XDG_CONFIG_HOME"/kglobalshortcutsrc'
send --quit
wait_exit "$APP_PID" 10 >/dev/null
kill "$HOLD_PID" 2>/dev/null
exec 7>&-
