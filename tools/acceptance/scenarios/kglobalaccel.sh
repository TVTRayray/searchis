#!/usr/bin/env bash
# KGlobalAccel session: nested KWin started WITHOUT --no-global-shortcuts so that its
# kglobalaccel runs on the private bus with a private kglobalshortcutsrc.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation kglobalaccel

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5

for i in $(seq 1 100); do
  busctl --user status org.kde.kglobalaccel >/dev/null 2>&1 && break
  sleep 0.05
done
"$BIN/searchis-accept-probe" shortcut >shortcut.log 2>&1 &
sp=$!
wait_for shortcut.log '^SHORTCUT_LISTENING|^SHORTCUT_CONNECT' 10
check kglobalaccel/register "Alt+O registered via zbus" grep -q '^SHORTCUT_SET ok Alt+O' shortcut.log
check kglobalaccel/other-component "another component took Ctrl+Alt+K" grep -q '^OTHER_SET ok Ctrl+Alt+K' shortcut.log
check kglobalaccel/conflict "changing to Ctrl+Alt+K → SHORTCUT_CONFLICT" \
  grep -q '^SHORTCUT_CHANGE err SHORTCUT_CONFLICT' shortcut.log
check kglobalaccel/kept "Alt+O still effective after the conflict" grep -q '^SHORTCUT_CURRENT Alt+O' shortcut.log
sleep 0.3
echo "chord alt+o" >&7
wait_for shortcut.log '^SHORTCUT_INVOKE_EVENT' 20
check kglobalaccel/key-signal "pressing Alt+O (fake_input keyboard) delivered ToggleSearch" \
  grep -q '^SHORTCUT_KEY_EVENT Command { command: ToggleSearch, source: GlobalShortcut' shortcut.log
check kglobalaccel/invoke-signal "invokeShortcut delivered ToggleSearch" \
  grep -q '^SHORTCUT_INVOKE_EVENT Command { command: ToggleSearch, source: GlobalShortcut' shortcut.log
check kglobalaccel/config-private "shortcut persisted only in the private XDG_CONFIG_HOME" \
  bash -c 'sleep 1; grep -rqs "toggle_picker" "$XDG_CONFIG_HOME"/kglobalshortcutsrc'
wait_exit "$sp" 5
exec 7>&-
