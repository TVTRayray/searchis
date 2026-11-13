#!/usr/bin/env bash
# G6 settings-onboarding nested session (settings view): the real `searchis` binary (release) with
# SEARCHIS_ACCEPTANCE_PROBE=1, private XDG dirs, a stand-in FileChooser portal and stand-in xdg-open.
# Covers contract 36's parity table: S1 sections and tray-command positioning (IPC), every setting read / written
# (autostart against the private XDG_CONFIG_HOME, auto paste, theme, max results, trash purge, export dir
# via the portal, templates dir via xdg-open), shortcut change failure keeping the old value, the shortcut
# dialog, zip export / import / reset (sensitive confirmation, Key-conflict choice, progress while the UI keeps
# rendering) and the AC-36 round trip (export → reset → import → same snippets and template bytes).
# Probe lines carry section ids, setting keys, result codes and counts only — never paths, keys or bodies.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation settings
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"
TPL="$XDG_DATA_HOME/io.searchis.desktop/templates"

# ---------------------------------------------------------------- stand-ins (never the real desktop)
mkdir -p stub export pick backups
cat >stub/xdg-open <<STUB
#!/usr/bin/env bash
echo "XDG_OPEN \$*" >>"$WORK/open.log"
STUB
cat >stub/xdg-mime <<'STUB'
#!/usr/bin/env bash
exit 1
STUB
chmod +x stub/*
export PATH="$WORK/stub:$PATH"
: >pick.list
: >save.list
export PORTAL_PICK_LIST="$WORK/pick.list" PORTAL_SAVE_LIST="$WORK/save.list"
mkfifo portal.in
"$BIN/searchis-accept-portal" light <portal.in >portal.log 2>&1 &
exec 8>portal.in
wait_for portal.log '^PORTAL_READY' 5 || fail settings/portal "portal stand-in not ready: $(cat portal.log)"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5 || fail settings/driver "driver keyboard not ready: $(cat driver.log)"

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
# press <driver-command> <probe-regex> [timeout]: send keys and wait for one more matching probe line.
press() {
  local n
  n=$(count app.log "$2")
  k "$1"
  wait_count app.log "$2" $((n + 1)) "${3:-5}"
}
send() { timeout 10 "$APP" "$@" >>client.log 2>&1; }
setting() { "$SEED" show-settings 2>&1 | sed -E 's/.*[ ]'"$1"'=([^ ]*).*/\1/'; }
tabs() { local i; for ((i = 0; i < $1; i++)); do k tab; sleep 0.12; done; }
# btabs N: Shift+Tab from the window root wraps to the last control (reset = 1, import = 2, export = 3).
btabs() { local i; for ((i = 0; i < $1; i++)); do k "chord shift+tab"; sleep 0.12; done; }
# top: the settings view is (re)opened with the window focus on its root, so Tab counts start from the first control.
top() {
  local n
  n=$(count app.log 'settings-opened ')
  send --settings
  wait_count app.log 'settings-opened ' $((n + 1)) 5
  sleep 0.4
}
# A rich fixture: sample (groups, a sensitive snippet, a md template) + 60 plain snippets for max-results.
"$SEED" sample >seed.log 2>&1 && "$SEED" onboarded >>seed.log 2>&1 && "$SEED" many 60 >>seed.log 2>&1
"$SEED" nested-groups >>seed.log 2>&1
check settings/seed "fixtures written" test "$(grep -c SEED_FAILED seed.log)" = 0

# Four ~19 MB incompressible template files: the first manager scan auto-imports them, so the export below runs long
# enough to show that the interface keeps rendering while the background thread works.
mkdir -p "$TPL"
for i in 1 2 3 4; do head -c 19000000 /dev/urandom >"$TPL/large-$i.bin"; done
# AC-36 fixture: an xlsx template, two group levels with snippets in the child group, and a template in the trash.
python3 -I - "$TPL/budget.xlsx" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], "w") as z:
    z.writestr("[Content_Types].xml", '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>')
PY

"$APP" --background >app.log 2>app.err &
APP_PID=$!
check settings/startup "resident process ready" wait_for app.log ' ready$' 15

# ---------------------------------------------------------------- tray / IPC commands position the sections
send --about
check settings/about-route "--about (tray 'About') opens the settings view at the about section" \
  wait_for app.log 'settings-opened section=about' 8
check settings/about-section "the about section is the active section" wait_for app.log 'settings-section section=about' 3
sleep 0.8
# The opened manager scanned the templates directory: put one imported template into the trash (AC-36 fixture).
wait_for app.log 'manager-scan ' 10
"$SEED" trash large-4 >>seed.log 2>&1
check settings/seed-trash "a template was moved to the trash for the round trip" test "$(grep -c SEED_FAILED seed.log)" = 0
send --settings
check settings/settings-route "--settings (tray 'Settings') returns to the first section" \
  wait_for app.log 'settings-opened section=shortcuts' 5
sleep 0.5

# ---------------------------------------------------------------- global shortcut: change, and failure keeps the old value
# KGlobalAccel answers on the private bus even with --no-global-shortcuts (the key press path is covered by the
# kglobalaccel session below), so a valid change registers and is saved; an invalid one must leave both untouched.
top
check settings/shortcut-initial "global shortcut is the default Alt+O" test "$(setting shortcut)" = "Alt+O"
tabs 1
k "chord ctrl+a"
k "type Ctrl+Alt+K"
press enter 'settings-shortcut result=' 10
check settings/shortcut-change "a valid shortcut registers with KGlobalAccel and is saved" \
  bash -c "grep -q 'settings-shortcut result=ok' app.log && [[ \"\$('$SEED' show-settings 2>&1)\" == *shortcut=Ctrl+Alt+K* ]]"
k "chord ctrl+a"
k "type banana"
press enter 'settings-shortcut result=' 10
check settings/shortcut-failure-code "an invalid shortcut is refused with an error code" \
  bash -c "[[ \$(grep -c 'settings-shortcut result=' app.log) -ge 2 ]] && ! grep 'settings-shortcut result=' app.log | tail -1 | grep -q 'result=ok'"
check settings/shortcut-failure-kept "the saved shortcut is still Ctrl+Alt+K after the refused change" \
  test "$(setting shortcut)" = "Ctrl+Alt+K"

# ---------------------------------------------------------------- autostart: actual XDG Autostart file (private XDG_CONFIG_HOME)
AUTOSTART="$XDG_CONFIG_HOME/autostart/io.searchis.desktop"
check settings/autostart-initial "no autostart file yet: actual state is disabled" test ! -e "$AUTOSTART"
top
tabs 2
press space 'settings-autostart result=ok actual=true' 8
check settings/autostart-on "switch on writes the entry in the private XDG_CONFIG_HOME with --background" \
  bash -c "grep -q '^Exec=.* --background' '$AUTOSTART' && ! grep -q '^Hidden=true' '$AUTOSTART'"
check settings/autostart-setting "launchAtLogin follows the actual state" test "$(setting launchAtLogin)" = "true"
press space 'settings-autostart result=ok actual=false' 8
check settings/autostart-off "switch off disables the entry (never touches the real autostart directory)" \
  bash -c "! grep -q '^X-GNOME-Autostart-enabled=true' '$AUTOSTART' || grep -q 'Hidden=true\|enabled=false' '$AUTOSTART'"
check settings/autostart-setting-off "launchAtLogin false after switching off" test "$(setting launchAtLogin)" = "false"

# ---------------------------------------------------------------- auto paste
top
tabs 3
press space 'settings-saved key=autoPaste result=ok' 5
check settings/auto-paste-off "auto paste switched off and saved" test "$(setting autoPaste)" = "false"
press space 'settings-saved key=autoPaste result=ok' 5
check settings/auto-paste-on "auto paste switched on and saved" test "$(setting autoPaste)" = "true"

# ---------------------------------------------------------------- theme names and immediate effect
top
tabs 5
press enter 'theme palette=ember-dark' 5
check settings/theme-dark "dark card applies 'ember-dark' immediately" wait_for app.log 'settings-saved key=theme result=ok' 3
check settings/theme-dark-saved "theme dark saved" test "$(setting theme)" = "dark"
k "chord shift+tab"; sleep 0.2
press enter 'theme palette=botanical-light' 5
check settings/theme-light-saved "light card applies 'botanical-light' and saves" test "$(setting theme)" = "light"
tabs 2
k enter; sleep 0.5
check settings/theme-system-saved "follow-system card saves theme=system" test "$(setting theme)" = "system"

# ---------------------------------------------------------------- shortcut dialog (Ctrl+/ from the settings view)
press "chord ctrl+slash" 'dialog kind=shortcuts groups=7 items=' 5
check settings/shortcut-dialog "Ctrl+/ opens the shortcut dialog inside the settings view" \
  wait_for app.log 'dialog kind=shortcuts groups=7 items=' 3
sleep 0.5
k escape
sleep 0.9
n=$(count app.log 'manager-route route=library')
k escape
check settings/esc-back "Esc (no dialog open) returns from settings to the library" \
  wait_count app.log 'manager-route route=library' $((n + 1)) 3

# ---------------------------------------------------------------- export directory: portal picker, validation, restore default
top
tabs 8
printf '%s\n' "$WORK/export" >pick.list
press enter 'settings-saved key=exportDir result=' 8
check settings/export-dir-portal "the directory portal is asked for a directory (not a file)" \
  wait_for portal.log 'PORTAL_PICK n=1 multiple=false directory=true' 3
check settings/export-dir-saved "picked directory validated and saved" \
  bash -c "[[ \"\$('$SEED' show-settings 2>&1)\" == *exportDir=$WORK/export* ]]"
printf '%s\n' "$WORK/seed.log" >pick.list
press enter 'settings-saved key=exportDir result=' 8
check settings/export-dir-invalid "a file instead of a directory is refused (setting unchanged)" \
  bash -c "grep 'settings-saved key=exportDir' app.log | tail -1 | grep -qv 'result=ok' && [[ \"\$('$SEED' show-settings 2>&1)\" == *exportDir=$WORK/export* ]]"
k tab; sleep 0.15
press enter 'settings-saved key=exportDir result=ok' 8
check settings/export-dir-default "restore default clears the custom directory" \
  bash -c "[[ \"\$('$SEED' show-settings 2>&1)\" == *exportDir=none* ]]"
# Typed path + Enter (the dialog-less path when the portal is unavailable).
top
tabs 7
k "chord ctrl+a"
k "type $WORK/export"
press enter 'settings-saved key=exportDir result=ok' 8
check settings/export-dir-typed "a typed directory is applied with Enter" \
  bash -c "[[ \"\$('$SEED' show-settings 2>&1)\" == *exportDir=$WORK/export* ]]"

# ---------------------------------------------------------------- templates directory opens through xdg-open (argument array)
top
tabs 10
press enter 'settings-templates-open result=ok' 8
check settings/templates-open "the templates directory is opened with the system opener" \
  wait_for open.log "^XDG_OPEN $TPL\$" 5

# ---------------------------------------------------------------- data: max results (applies to the next quick search) and trash purge
top
tabs 11
k enter; sleep 0.4
k down; sleep 0.3
press enter 'settings-saved key=maxResultsCount result=ok' 6
check settings/max-results-saved "max results 20 → 50 saved" bash -c "[[ \"\$('$SEED' show-settings 2>&1)\" == *maxResults=50* ]]"
send --toggle
check settings/max-results-effect "the next quick search shows at most 50 of the 60+ items" \
  wait_for app.log 'quick-search-results shown=50 total=[67][0-9]' 8
send --toggle
wait_for app.log 'quick-search-closed by=toggle' 5
sleep 0.5
top
tabs 12
k enter; sleep 0.4
k down; sleep 0.3
press enter 'settings-saved key=trashAutoPurgeDays result=ok' 6
check settings/trash-days-saved "trash auto purge 关闭 → 7 days saved" bash -c "[[ \"\$('$SEED' show-settings 2>&1)\" == *trashDays=7* ]]"

# Restart: the settings are read back from the database (autostart actual state included). The second process
# appends to the same probe log, so counts below compare against the numbers before the restart.
n=$(count app.log 'quick-search-results shown=50 total=[67][0-9]')
send --quit
wait_exit "$APP_PID" 10 >/dev/null
"$APP" --background >>app.log 2>>app.err &
APP_PID=$!
sleep 1
wait_count app.log ' ready$' 2 15
send --toggle
check settings/max-results-restart "after a restart the quick search still shows 50 results" \
  wait_count app.log 'quick-search-results shown=50 total=[67][0-9]' $((n + 1)) 8
send --toggle
sleep 0.6

# ---------------------------------------------------------------- backup: export (sensitive confirmation, progress, zip layout)
FP="$ACCEPT_DIR/backup-fingerprint.py"
fingerprint() { python3 -I "$FP" "$1" 2>&1; }
top
btabs 3
press enter 'backup-export stage=preview result=sensitive count=' 8
check settings/export-sensitive-dialog "a library with a sensitive snippet asks for confirmation first" \
  wait_for app.log 'dialog kind=sensitive-export count=' 3
sleep 0.5
k escape
sleep 0.9
check settings/export-sensitive-cancel "cancelling the confirmation never reaches the save dialog" \
  test "$(count portal.log '^PORTAL_SAVE')" = 0
# Confirm: Enter picks the primary button; the save dialog stand-in answers with backups/a.zip.
printf '%s\n' "$WORK/backups/a.zip" >save.list
top
btabs 3
press enter 'backup-export stage=preview result=sensitive count=' 8
sleep 0.6
k enter
check settings/export-save-dialog "after confirming, the save dialog (portal SaveFile) is asked" \
  wait_for portal.log '^PORTAL_SAVE n=1' 5
check settings/export-done "export finished in the background (done, ok)" \
  wait_for app.log 'backup-export stage=done result=ok snippets=' 60
check settings/export-zip-layout "the zip holds backup.json, the xlsx / md templates and all four large files (one of them trashed)" \
  bash -c "python3 -I -c \"import zipfile,sys; z=zipfile.ZipFile('$WORK/backups/a.zip'); n=z.namelist(); sys.exit(0 if 'backup.json' in n and 'templates/budget.xlsx' in n and sum(1 for x in n if x.startswith('templates/') and x.endswith('.bin'))==4 else 1)\""
frames=$(awk '/ settings-busy .*active=true/{on=1;next} / settings-busy .*active=false/{on=0} on&&/settings-busy-frame/{c++} END{print c+0}' app.log)
check settings/export-ui-alive "the window kept rendering while exporting ($frames frames during the busy state)" test "$frames" -ge 3
check settings/export-no-overwrite-hint "the export never overwrites: a.zip exists once and no .part file is left behind" \
  bash -c "[[ -f '$WORK/backups/a.zip' ]] && ! ls '$WORK/backups'/.*.part >/dev/null 2>&1"
fingerprint "$WORK/backups/a.zip" >fp-a.txt
check settings/fingerprint-a "fingerprint of the first export computed" grep -q '^SNIPPETS [0-9]* [0-9a-f]\{64\}$' fp-a.txt

# ---------------------------------------------------------------- reset to examples: confirmation, templates cleared
top
btabs 1
press enter 'dialog kind=reset-examples' 5
sleep 0.5
k escape
sleep 0.9
check settings/reset-cancel "Esc on the confirmation resets nothing" test "$(count app.log 'backup-reset ')" = 0
top
btabs 1
press enter 'dialog kind=reset-examples' 5
sleep 0.5
k enter
check settings/reset-done "confirmed reset finished (examples written)" wait_for app.log 'backup-reset result=ok count=[0-9]+' 30
sleep 0.8
check settings/reset-templates-cleared "reset removed the template files (large-*.bin gone)" \
  bash -c "! ls '$TPL'/large-* >/dev/null 2>&1"
check settings/reset-reload "the library reloads with the example data only" \
  bash -c "grep 'manager-library ' app.log | tail -1 | grep -qv 'rows=70'"

# ---------------------------------------------------------------- import: invalid file is refused, nothing changes
printf '%s\n' "$WORK/seed.log" >pick.list
top
btabs 2
press enter 'backup-import stage=validate' 20
check settings/import-invalid "a non-backup file is refused by validation (no change)" \
  wait_for app.log 'backup-import stage=validate result=(invalid|IMPORT_[A-Z_]+)' 5
sleep 0.5
k enter
sleep 0.9

# ---------------------------------------------------------------- import: Key conflicts → cancel keeps everything, overwrite imports
# A snippet created after the reset takes one of the backup's keys: the import must ask what to do with the conflict.
"$SEED" snippet many-002 "local body written after the reset" >>seed.log 2>&1
printf '%s\n' "$WORK/backups/a.zip" >pick.list
top
btabs 2
press enter 'backup-import stage=preview' 40
check settings/import-preview "validation + preview of the zip: new / update / conflict counts (1 Key conflict)" \
  wait_for app.log 'backup-import stage=preview new=[0-9]+ update=[0-9]+ conflicts=1' 3
check settings/import-conflict-dialog "the Key-conflict choice dialog (G5b component) opens for the colliding key" \
  wait_for app.log 'dialog kind=key-conflict count=1' 3
sleep 0.6
k escape
check settings/import-cancel "Esc cancels: the staged import is discarded" wait_for app.log 'backup-import stage=discarded' 5
sleep 0.9
check settings/import-cancel-nothing "nothing from the backup was imported (many-001 is still absent)" \
  bash -c "! '$SEED' dump many-001 >/dev/null 2>&1"
top
btabs 2
press enter 'backup-import stage=preview' 40
sleep 0.6
k enter
check settings/import-done "overwrite chosen: committed in one transaction, the conflicting local record replaced (done, replaced=1)" \
  wait_for app.log 'backup-import stage=done result=ok inserted=[0-9]+ updated=[0-9]+ replaced=1' 60
check settings/import-restored "many-001 from the backup is back" bash -c "'$SEED' dump many-001 >/dev/null 2>&1"
sleep 1.0

# ---------------------------------------------------------------- AC-36 round trip: export again and compare with the first export
printf '%s\n' "$WORK/backups/b.zip" >save.list
top
btabs 3
press enter 'backup-export stage=preview' 10
sleep 0.6
k enter
wait_for portal.log '^PORTAL_SAVE n=1' 5
n=$(count app.log 'backup-export stage=done result=ok')
wait_count app.log 'backup-export stage=done result=ok' $((n + 0)) 60
for i in $(seq 1 120); do [[ -f "$WORK/backups/b.zip" ]] && grep -c 'backup-export stage=done result=ok' app.log | grep -q '^2$' && break; sleep 0.5; done
fingerprint "$WORK/backups/b.zip" >fp-b.txt
grep '^ROW' fp-a.txt | sort >rows-a.txt
grep '^ROW' fp-b.txt | sort >rows-b.txt
examples=$(grep 'backup-reset result=ok' app.log | tail -1 | sed -E 's/.*count=([0-9]+).*/\1/')
check settings/ac36-snippets "export → reset → import: every exported snippet (groups, text, md / xlsx / trashed templates) is restored identically (AC-36)" \
  test "$(comm -23 rows-a.txt rows-b.txt | wc -l)" = 0 -a "$(grep -c '^ROW' rows-a.txt)" -ge 70
check settings/ac36-extra "the only additional rows are the $examples example snippets the reset wrote (import merges, never deletes)" \
  test "$(comm -13 rows-a.txt rows-b.txt | wc -l)" = "$examples"
check settings/ac36-files "template file bytes identical after the round trip (AC-36)" \
  bash -c "[[ \"\$(grep '^FILES' fp-a.txt)\" == \"\$(grep '^FILES' fp-b.txt)\" ]]"
check settings/ac36-files-restored "the large templates are back in the private templates directory (three live, one in .trash)" \
  bash -c "[[ \$(ls '$TPL'/large-* 2>/dev/null | wc -l) == 3 && \$(ls '$TPL'/.trash/*.bin 2>/dev/null | wc -l) == 1 && -f '$TPL/budget.xlsx' ]]"

# ---------------------------------------------------------------- privacy: probes and logs never carry bodies, keys or paths
check settings/privacy-probe "probe log has no snippet bodies, keys or file names" \
  bash -c "! grep -qE 'many-0|批量条目|large-|a\\.zip|backups' app.log"
check settings/privacy-log "diagnostic logs have no snippet bodies, keys or file names" \
  bash -c "! grep -rqE 'many-0|批量条目|large-|a\\.zip' '$XDG_DATA_HOME/io.searchis.desktop' --include='*.log' 2>/dev/null"
check settings/stderr-clean "the application wrote no panic or error to stderr" \
  bash -c "! grep -qiE 'panick|error' app.err || [[ \$(grep -viE 'flush|startup_environment|shortcut_register' app.err | grep -ciE 'panick|error') == 0 ]]"
send --quit
wait_exit "$APP_PID" 10 >/dev/null
exec 7>&- 8>&-
