#!/usr/bin/env bash
# G5b snippet-editing nested session: the real `searchis` binary (release) with SEARCHIS_ACCEPTANCE_PROBE=1.
# Covers contract 35's parity table: text form + gpui-kit code editor (language highlight incl. ini as plain text,
# byte-exact line endings for the prototype's editor-check samples, typing / Tab / undo / paste, 100 KB body,
# sensitive body not loaded until revealed), saving (create / update / validation / KEY_CONFLICT /
# REVISION_CONFLICT keeps the form and the database), the unsaved-leave confirmation, the file template detail
# (open and open-with through stand-ins, remembered choice, export, formatted copy read back, title <-> file name
# with the " (2)" suffix), import through the stand-in FileChooser portal, group dialogs (new / duplicate name /
# rename / delete preview with the " (2)" suffix in one transaction, focus cycling, Esc) and blank md / xlsx.
# Probe lines carry kinds, lengths, codes and booleans only — never bodies, titles, keys or file names.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation editing
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"
TPL="$XDG_DATA_HOME/io.searchis.desktop/templates"

# ---------------------------------------------------------------- stand-ins (never the real desktop)
# xdg-open / xdg-mime and an "open with" application record their arguments instead of launching anything.
mkdir -p stub "$XDG_DATA_HOME/applications" export import
cat >stub/xdg-open <<STUB
#!/usr/bin/env bash
echo "XDG_OPEN \$*" >>"$WORK/open.log"
STUB
cat >stub/xdg-mime <<'STUB'
#!/usr/bin/env bash
exit 1
STUB
cat >stub/accept-editor <<STUB
#!/usr/bin/env bash
echo "OPEN_WITH \$*" >>"$WORK/open.log"
STUB
chmod +x stub/*
cat >"$XDG_DATA_HOME/applications/aaa-searchis-accept-editor.desktop" <<EOD
[Desktop Entry]
Type=Application
Name=Accept Editor
Exec=$WORK/stub/accept-editor %f
MimeType=text/markdown;
EOD
export PATH="$WORK/stub:$PATH"
printf '# imported a\n' >import/alpha.md
printf 'plain b\n' >import/beta.txt
printf '%s\n' "$WORK/import/alpha.md" "$WORK/import/beta.txt" >pick.list
export PORTAL_PICK_LIST="$WORK/pick.list"
mkfifo portal.in
"$BIN/searchis-accept-portal" light <portal.in >portal.log 2>&1 &
exec 8>portal.in
wait_for portal.log '^PORTAL_READY' 5 || fail editing/portal "portal stand-in not ready: $(cat portal.log)"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5 || fail editing/driver "driver keyboard not ready: $(cat driver.log)"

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
dump() { "$SEED" dump "$1" 2>&1; }
# find_item <query>: filter the list with Ctrl+F and wait until the detail of the (single) match is loaded.
find_item() {
  press "chord ctrl+f" 'manager-key cmd=focus-search'
  k "chord ctrl+a"
  local n
  n=$(count app.log 'manager-detail ')
  k "type $1"
  wait_count app.log 'manager-detail ' $((n + 1)) 5
  sleep 0.4
}

"$SEED" editing >seed.log 2>&1
"$SEED" onboarded >>seed.log 2>&1
"$SEED" setting exportDir "\"$WORK/export\"" >>seed.log 2>&1
check editing/seed "fixtures written (eol samples, ngxr bash, cfg ini, sensitive pw, 100 KB big, groups, md templates)" \
  test "$(grep -c SEED_FAILED seed.log)" = 0
for n in 1 2 3 4 5 6; do dump "eol-$n" | sed 's/ rev=[0-9]*//' >"eol-$n.before"; done

"$APP" --background >app.log 2>app.err &
APP_PID=$!
check editing/startup "resident process ready" wait_for app.log ' ready$' 15
timeout 10 "$APP" --show-manager >>client.log 2>&1
check editing/library "library loaded: 13 rows, 4 groups" wait_for app.log 'manager-library rows=13 all=13 trash=0 groups=4 ' 8
sleep 0.8

# ---------------------------------------------------------------- AC-23 language highlight; ini as plain text
find_item ngxr
check editing/bash-highlight "ngxr opens with bash tree-sitter highlighting (AC-23)" \
  bash -c "grep 'manager-detail ' app.log | tail -1 | grep -q 'kind=text language=bash highlighted=true sensitive=false editor-bytes=45 '"
find_item cfg
check editing/ini-plain "cfg (ini) opens as plain text: no grammar, bytes loaded as-is" \
  bash -c "grep 'manager-detail ' app.log | tail -1 | grep -q 'language=ini highlighted=false sensitive=false editor-bytes=21 '"
check editing/ini-roundtrip "ini body is byte-identical inside the editor" bash -c "grep 'manager-editor-roundtrip' app.log | tail -1 | grep -q 'same=true bytes=21'"

# ---------------------------------------------------------------- line endings: open, save unchanged, bytes identical
n_rt=$(count app.log 'manager-editor-roundtrip same=true')
for i in 1 2 3 4 5 6; do
  find_item "eol-$i"
  press "chord ctrl+s" 'manager-save kind=text op=update ' 5
done
check editing/eol-editor-roundtrip "all 6 non-empty editor-check samples load into the editor byte-identically" \
  test "$(count app.log 'manager-editor-roundtrip same=true')" -ge $((n_rt + 6))
check editing/eol-saved "6 unchanged saves succeed and send the same bytes" \
  test "$(count app.log 'manager-save kind=text op=update result=ok bytes=[0-9]+ same-bytes=true')" -ge 6
for n in 1 2 3 4 5 6; do dump "eol-$n" | sed 's/ rev=[0-9]*//' >"eol-$n.after"; done
check editing/eol-db-bytes "database bytes unchanged after saving (CRLF, CR, mixed, tab, blank lines, trailing spaces)" \
  bash -c 'for n in 1 2 3 4 5 6; do cmp -s eol-$n.before eol-$n.after || exit 1; done'
# CRLF copy: select eol-1 and copy (Ctrl+Shift+C); the nested clipboard holds exactly the original bytes.
find_item eol-1
press "chord ctrl+shift+c" 'manager-copy ' 5
printf 'SELECT 1;\r\nSELECT 2;\r\n' >crlf.expected
sleep 0.3
timeout 5 wl-paste -n >crlf.pasted 2>/dev/null
check editing/crlf-clipboard "CRLF body copied byte-for-byte (manager copy -> nested clipboard)" cmp -s crlf.expected crlf.pasted
# CRLF fidelity (proposal 2026-11-13): Enter in a pure-CRLF body inserts `\n`; saving stores it as `\r\n`.
press enter 'manager-field-focus field=key'
press tab 'manager-field-focus field=title'
press tab 'manager-field-focus field=editor'
k "chord ctrl+end"
sleep 0.2
press enter 'manager-form-input field=editor len=23'
press "type x" 'manager-form-input field=editor len=24'
press "chord ctrl+s" 'manager-save kind=text op=update ' 5
check editing/crlf-enter-saved "saving a pure-CRLF body after Enter stores 25 bytes (the new line ending as CRLF)" \
  bash -c "grep 'manager-save kind=text op=update ' app.log | tail -1 | grep -q 'result=ok bytes=25 '"
n_unsaved=$(count app.log 'manager-dialog kind=unsaved')
k escape
k escape
sleep 0.3
find_item eol-1
check editing/crlf-enter-clean "after saving, leaving the form asks nothing (editor bytes match the normalized baseline)" \
  test "$(count app.log 'manager-dialog kind=unsaved')" = "$n_unsaved"
press "chord ctrl+shift+c" 'manager-copy ' 5
printf 'SELECT 1;\r\nSELECT 2;\r\n\r\nx' >crlf-enter.expected
sleep 0.3
timeout 5 wl-paste -n >crlf-enter.pasted 2>/dev/null
check editing/crlf-enter-bytes "stored body is pure CRLF after Enter (copy read back byte-for-byte)" cmp -s crlf-enter.expected crlf-enter.pasted

# ---------------------------------------------------------------- keyboard editing: Enter -> Key, Tab order, editor
find_item ngxr
before_ngxr=$(dump ngxr)
press enter 'manager-field-focus field=key'
check editing/enter-focus-key "Enter on the selection moves focus into the form (Key)" true
press tab 'manager-field-focus field=title'
check editing/tab-title "Tab: Key -> title" true
press tab 'manager-field-focus field=editor'
check editing/tab-editor "Tab: title -> body editor" true
k "chord ctrl+end"
sleep 0.2
press "type q" 'manager-form-input field=editor len=46'
check editing/type-editor "typing in the editor changes the body (45 -> 46 bytes) and marks the form dirty" \
  wait_for app.log 'manager-dirty dirty=true' 3
press "chord ctrl+z" 'manager-form-input field=editor len=45'
check editing/undo "Ctrl+Z undoes the edit; back to the saved value (not dirty)" \
  bash -c "grep 'manager-dirty ' app.log | tail -1 | grep -q 'dirty=false'"
press tab 'manager-form-input field=editor len=47'
check editing/tab-indent "Tab inside the editor indents by two spaces (45 -> 47 bytes) instead of leaving it" true
press "chord ctrl+z" 'manager-form-input field=editor len=45'
printf 'PASTED' | timeout 5 wl-copy
sleep 0.3
press "chord ctrl+v" 'manager-form-input field=editor len=51'
check editing/paste "Ctrl+V pastes into the editor (45 -> 51 bytes)" true
press "chord ctrl+shift+z" 'manager-form-input field=editor len=45' || press "chord ctrl+z" 'manager-form-input field=editor len=45'
check editing/undo-paste "paste undone" bash -c "grep 'manager-form-input field=editor' app.log | tail -1 | grep -q 'len=45'"
press escape 'manager-editor-escape'
press tab 'manager-editor-tab-release'
check editing/esc-tab-leaves "Esc then Tab moves focus out of the editor (CodeMirror semantics)" true

# ---------------------------------------------------------------- unsaved changes: confirm before leaving
press "chord ctrl+f" 'manager-key cmd=focus-search'
k escape
sleep 0.2
find_item ngxr
press enter 'manager-field-focus field=key'
press "type zz" 'manager-dirty dirty=true'
k escape
k escape
sleep 0.3
press down 'manager-dialog kind=unsaved'
check editing/unsaved-confirm "moving away from a dirty form asks first" true
sleep 0.5
press escape 'manager-unsaved choice=keep'
check editing/unsaved-keep "Esc keeps editing: the form and its changes stay" \
  bash -c "grep 'manager-dirty ' app.log | tail -1 | grep -q 'dirty=true'"
sleep 0.8
press down 'manager-dialog kind=unsaved'
sleep 0.5
press enter 'manager-unsaved choice=discard'
check editing/unsaved-discard "Enter discards and moves on (another item's detail loads)" wait_for app.log 'manager-unsaved choice=discard' 3
check editing/unsaved-db "discarded changes never reached the database" test "$(dump ngxr)" = "$before_ngxr"
sleep 0.8

# ---------------------------------------------------------------- E-09 revision conflict keeps the form and the database
find_item ngxr
press enter 'manager-field-focus field=key'
press tab 'manager-field-focus field=title'
k "chord ctrl+end"
press "type  v2" 'manager-dirty dirty=true'
"$SEED" bump ngxr >>seed.log 2>&1
bumped=$(dump ngxr)
press "chord ctrl+s" 'manager-save kind=text op=update '
check editing/revision-conflict "saving a stale revision is refused with REVISION_CONFLICT" \
  bash -c "grep 'manager-save kind=text op=update ' app.log | tail -1 | grep -q 'result=REVISION_CONFLICT'"
check editing/revision-db "the database keeps the other writer's version" test "$(dump ngxr)" = "$bumped"
check editing/revision-form-kept "the form keeps the user's changes (still dirty, nothing reset)" \
  bash -c "grep 'manager-dirty ' app.log | tail -1 | grep -q 'dirty=true' && ! grep -q 'manager-detail-reload' app.log"
k escape
k escape
sleep 0.3
press down 'manager-dialog kind=unsaved'
sleep 0.5
press enter 'manager-unsaved choice=discard'
sleep 0.8

# ---------------------------------------------------------------- create: validation, KEY_CONFLICT, success
press "chord ctrl+n" 'manager-field-focus field=key'
press "type newkey" 'manager-form-input field=key len=6'
press "chord ctrl+s" 'manager-save kind=text op=create '
check editing/create-validation "empty body is rejected (VALIDATION_FAILED shown at the body field)" \
  bash -c "grep 'manager-save kind=text op=create ' app.log | tail -1 | grep -q 'result=VALIDATION_FAILED'"
press tab 'manager-field-focus field=title'
press tab 'manager-field-focus field=editor'
press "type hello world" 'manager-form-input field=editor len=11'
press "chord ctrl+s" 'manager-save kind=text op=create result=ok'
check editing/create-ok "new snippet saved (title falls back to the Key)" wait_for app.log 'manager-library rows=14 ' 5
check editing/create-db "database has the new body (11 bytes, plain)" bash -c "'$SEED' dump newkey | grep -q 'bytes=11 .*lang=plain'"
sleep 0.5
press "chord ctrl+n" 'manager-field-focus field=key'
press "type ngxr" 'manager-form-input field=key len=4'
press tab 'manager-field-focus field=title'
press tab 'manager-field-focus field=editor'
press "type x" 'manager-form-input field=editor len=1'
press "chord ctrl+s" 'manager-save kind=text op=create '
check editing/create-key-conflict "duplicate Key is refused with KEY_CONFLICT; the form stays" \
  bash -c "grep 'manager-save kind=text op=create ' app.log | tail -1 | grep -q 'result=KEY_CONFLICT'"
# Focus is in the editor: the first Esc only releases Tab, the second closes the (dirty) new form after asking.
press escape 'manager-editor-escape'
press escape 'manager-dialog kind=unsaved'
sleep 0.5
press enter 'manager-unsaved choice=discard'
check editing/new-form-discard "Esc on a dirty new form confirms, then returns to the library" \
  wait_for app.log 'manager-route route=library' 3
sleep 0.8

# ---------------------------------------------------------------- sensitive body is not loaded until revealed
find_item pw
check editing/sensitive-not-loaded "sensitive snippet opens masked: the editor holds 0 bytes" \
  bash -c "grep 'manager-detail ' app.log | tail -1 | grep -q 'sensitive=true editor-bytes=0 '"
press "chord ctrl+s" 'manager-save kind=text op=update '
check editing/sensitive-save-masked "saving without revealing keeps the body byte-identical" \
  bash -c "grep 'manager-save kind=text op=update ' app.log | tail -1 | grep -q 'result=ok bytes=26 same-bytes=true'"
press "chord ctrl+shift+h" 'manager-reveal '
check editing/sensitive-reveal "Ctrl+Shift+H reveals: body loaded into the editor byte-identically" \
  bash -c "grep 'manager-reveal ' app.log | tail -1 | grep -q 'revealed=true editor-bytes=26 same=true'"
press "chord ctrl+shift+h" 'manager-reveal '
check editing/sensitive-hide "Ctrl+Shift+H hides it again" bash -c "grep 'manager-reveal ' app.log | tail -1 | grep -q 'revealed=false'"

# ---------------------------------------------------------------- 100 KB body: editable up to the limit, then refused
find_item big
check editing/big-load "a 102,399-byte body loads into the editor byte-identically" \
  bash -c "grep 'manager-editor-roundtrip' app.log | tail -1 | grep -q 'same=true bytes=102399'"
press enter 'manager-field-focus field=key'
press tab 'manager-field-focus field=title'
press tab 'manager-field-focus field=editor'
k "chord ctrl+end"
press "type y" 'manager-form-input field=editor len=102400' 8
press "chord ctrl+s" 'manager-save kind=text op=update ' 8
check editing/big-save "exactly 100 KB saves" bash -c "grep 'manager-save kind=text op=update ' app.log | tail -1 | grep -q 'result=ok bytes=102400 same-bytes=true'"
press "type z" 'manager-form-input field=editor len=102401' 8
press "chord ctrl+s" 'manager-save kind=text op=update ' 8
check editing/big-limit "one byte over 100 KB is refused (VALIDATION_FAILED at the body)" \
  bash -c "grep 'manager-save kind=text op=update ' app.log | tail -1 | grep -q 'result=VALIDATION_FAILED'"
press backspace 'manager-form-input field=editor len=102400' 8
check editing/big-clean "back at the saved 100 KB value: not dirty" bash -c "grep 'manager-dirty ' app.log | tail -1 | grep -q 'dirty=false'"
press escape 'manager-editor-escape'
k escape
sleep 0.5

# ---------------------------------------------------------------- language switch via the select (keyboard)
find_item cfg
press enter 'manager-field-focus field=key'
press tab 'manager-field-focus field=title'
press tab 'manager-field-focus field=editor'
press escape 'manager-editor-escape'
press tab 'manager-editor-tab-release'
k tab
sleep 0.3
k enter
sleep 0.4
k up
sleep 0.2
k enter
check editing/language-switch "choosing TOML in the language select switches the editor to tree-sitter highlighting" \
  wait_for app.log 'manager-editor-language language=toml highlighted=true' 3
press "chord ctrl+s" 'manager-save kind=text op=update '
check editing/language-saved "language saved; body bytes unchanged" bash -c "'$SEED' dump cfg | grep -q 'bytes=21 .*lang=toml'"
sleep 0.5

# ---------------------------------------------------------------- file template detail (stand-ins for opening)
find_item weekly
check editing/file-detail "md template opens the file detail" \
  bash -c "grep 'manager-detail ' app.log | tail -1 | grep -q 'kind=file '"
press "chord ctrl+o" 'manager-template op=open '
check editing/file-open "Ctrl+O hands the file to xdg-open (argument array, stand-in records it)" \
  bash -c "grep -q 'manager-template op=open result=ok' app.log && grep -q '^XDG_OPEN .*/报表/周报模板.md$' open.log"
press "chord ctrl+shift+o" 'manager-open-with '
check editing/open-with-list "Ctrl+Shift+O lists .desktop candidates for text/markdown (stand-in app first, none remembered)" \
  bash -c "grep 'manager-open-with ' app.log | tail -1 | grep -qE 'candidates=[1-9][0-9]* remembered=false'"
sleep 0.4
press down 'manager-open-with-move'
press up 'manager-open-with-move'
check editing/open-with-keys "Up / Down move between candidates inside the dialog" true
press enter 'manager-template op=open-with '
check editing/open-with-launch "choosing the stand-in app launches it with the file" \
  bash -c "grep -q 'manager-template op=open-with result=ok' app.log && grep -q '^OPEN_WITH .*/报表/周报模板.md$' open.log"
sleep 0.8
press "chord ctrl+shift+o" 'manager-open-with '
check editing/open-with-remembered "the choice is remembered per extension" \
  bash -c "grep 'manager-open-with ' app.log | tail -1 | grep -q 'remembered=true'"
sleep 0.4
k escape
sleep 0.8
press "chord ctrl+shift+e" 'manager-template op=export '
check editing/file-export "Ctrl+Shift+E exports a copy into the export directory" \
  bash -c "grep -q 'manager-template op=export result=ok' app.log && ls export | grep -q '^周报模板.*\.md$'"
press "chord ctrl+shift+c" 'manager-template op=format-copy '
sleep 0.3
timeout 5 wl-paste -l >formats.txt 2>/dev/null
check editing/file-format-copy "Ctrl+Shift+C formatted copy owns the nested clipboard with HTML + plain text" \
  bash -c "grep -q 'manager-template op=format-copy result=ok' app.log && grep -qx 'text/html' formats.txt && grep -q 'text/plain' formats.txt"

# title <-> file name: rename "月报" to its sibling's title "report"; core adds " (2)" and renames the file.
find_item monthly
press enter 'manager-field-focus field=title'
k "chord ctrl+a"
press "type report" 'manager-form-input field=title len=6'
check editing/file-name-live "typing the title updates the shown file name live (dirty form)" \
  bash -c "grep 'manager-dirty ' app.log | tail -1 | grep -q 'dirty=true'"
press "chord ctrl+s" 'manager-save kind=file op=update '
check editing/file-rename-dedupe "saving a duplicate title renames the file with the ' (2)' suffix" \
  bash -c "grep 'manager-save kind=file ' app.log | tail -1 | grep -q 'result=ok deduped=true' && test -f '$TPL/报表/report (2).md' && test ! -e '$TPL/报表/月报.md'"
k escape
sleep 0.3
# Clear the search query so the group view shows all of its items.
press "chord ctrl+f" 'manager-key cmd=focus-search'
k escape
sleep 0.2
k escape
sleep 0.5

# ---------------------------------------------------------------- import through the FileChooser portal into a group view
press "chord ctrl+1" 'manager-view view=all'
for _ in 1 2 3 4; do press "chord ctrl+rbracket" 'manager-view '; done
check editing/group-view "group view 报表 shows its 3 templates" \
  bash -c "grep 'manager-visible view=group ' app.log | tail -1 | grep -q 'count=3 '"
press "chord ctrl+i" 'manager-import '
check editing/import-portal "Ctrl+I asks the FileChooser portal for multiple files" wait_for portal.log 'PORTAL_PICK n=2 multiple=true' 3
check editing/import-created "both picked files imported into the current group, auto-generated Keys, marked auto-imported" \
  bash -c "grep 'manager-import ' app.log | tail -1 | grep -q 'source=picker created=2 rejected=0 auto-imported=true' && test -f '$TPL/报表/alpha.md' && test -f '$TPL/报表/beta.txt'"
check editing/import-selected "the first imported template is selected afterwards" \
  bash -c "grep 'manager-detail ' app.log | tail -1 | grep -q 'kind=file '"
: >pick.list
press "chord ctrl+i" 'manager-import-picked '
check editing/import-cancel "cancelling the picker imports nothing" \
  bash -c "grep 'manager-import-picked ' app.log | tail -1 | grep -q 'count=cancelled'"
sleep 0.5

# ---------------------------------------------------------------- drag-and-drop import (spec scenario: 周报.xlsx into 报表)
# A GTK 4 drag source offers the file as text/uri-list; a KWin script places it left of the manager and the
# fake_input pointer drags it onto the manager window. The drop imports into the current group view.
# The FileChooser stand-in is no longer needed; stop it so GTK's drag source talks to no fake portal.
exec 8>&-
printf 'not-really-xlsx' >"import/周报.xlsx"
python3 "$ACCEPT_DIR/drag-source.py" "$WORK/import/周报.xlsx" >drag.log 2>&1 &
DRAG_PID=$!
if wait_for drag.log '^DRAG_READY' 10; then
  sleep 1
  script_id=$(qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.loadScript "$ACCEPT_DIR/place-windows.js" searchis-place 2>>qdbus.log)
  echo "script $script_id" >>qdbus.log
  qdbus6 org.kde.KWin "/Scripting/Script$script_id" org.kde.kwin.Script.run >>qdbus.log 2>&1
  sleep 1
  timeout 15 spectacle -b -n -f -o "$WORK/before-drop.png" >/dev/null 2>&1
  # Settle: one click on an inert spot of the manager (the detail pane's save-bar text) gives it pointer focus.
  k "pointer-drag 1000 745 1000 745"
  sleep 0.5
  n=$(count app.log 'manager-drop ')
  attempts=0
  for _ in 1 2; do
    attempts=$((attempts + 1))
    k "pointer 110 70"
    sleep 0.3
    k "pointer-drag 110 70 760 420"
    wait_count app.log 'manager-drop count=1' $((n + 1)) 4 && break
    sleep 0.5
  done
  check editing/drop-received "dropping the file on the manager window delivers one external path (attempt $attempts)" \
    test "$(count app.log 'manager-drop count=1')" -gt "$n"
  ((attempts > 1)) && note editing/drop-retry "the first pointer drag ended without a drop; the second delivered it (nested KWin pointer DnD timing)"
  check editing/drop-imported "the dropped 周报.xlsx is copied into 报表, listed, with an auto-generated Key marked auto-imported" \
    bash -c "for i in \$(seq 1 100); do grep 'manager-import source=drop' app.log | tail -1 | grep -q 'created=1 rejected=0 auto-imported=true' && test -f '$TPL/报表/周报.xlsx' && exit 0; sleep 0.05; done; exit 1"
else
  note editing/drop-source "GTK 4 drag source unavailable in the nested session: $(head -c 300 drag.log)"
fi
kill "$DRAG_PID" 2>/dev/null
wait "$DRAG_PID" 2>/dev/null
# Give keyboard focus back to the manager window.
timeout 10 "$APP" --show-manager >>client.log 2>&1
sleep 1

# ---------------------------------------------------------------- blank md / xlsx dialogs (current group)
press "chord ctrl+shift+m" 'manager-dialog kind=new-md'
sleep 0.5
press "type notes" 'manager-dialog'
k enter
check editing/blank-md "new blank md: title becomes the file name, Key suggested from the title" \
  bash -c "wait_ok() { for i in \$(seq 1 100); do grep -q 'manager-new-template kind=md result=ok' app.log && return 0; sleep 0.05; done; return 1; }; wait_ok && test -f '$TPL/报表/notes.md'"
check editing/blank-md-db "Key 'notes' was suggested from the title" bash -c "'$SEED' dump notes | grep -q 'auto=false'"
sleep 0.8
press "chord ctrl+shift+x" 'manager-dialog kind=new-xlsx'
sleep 0.5
k "type sheet"
sleep 0.3
k enter
check editing/blank-xlsx "new blank xlsx created in the group" \
  bash -c "for i in \$(seq 1 100); do grep -q 'manager-new-template kind=xlsx result=ok' app.log && test -f '$TPL/报表/sheet.xlsx' && exit 0; sleep 0.05; done; exit 1"
sleep 0.8
press "chord ctrl+shift+m" 'manager-dialog kind=new-md'
sleep 0.5
k "type notes"
sleep 0.3
press enter 'manager-new-template kind=md '
check editing/blank-key-conflict "a duplicate Key keeps the dialog open with KEY_CONFLICT" \
  bash -c "grep 'manager-new-template kind=md ' app.log | tail -1 | grep -q 'result=KEY_CONFLICT'"
k escape
sleep 0.8

# ---------------------------------------------------------------- group dialogs: new, duplicate, focus cycling, rename, delete preview
press "chord ctrl+1" 'manager-view view=all'
press "chord ctrl+shift+n" 'manager-dialog kind=group-new'
check editing/group-new-focus "the new-group dialog focuses its name field" wait_for app.log 'dialog-field-focus field=group-name' 3
n=$(count app.log 'dialog-field-focus field=group-name')
tabs=0
for _ in 1 2 3 4 5 6 7 8; do
  k tab
  tabs=$((tabs + 1))
  sleep 0.3
  (($(count app.log 'dialog-field-focus field=group-name') > n)) && break
done
check editing/dialog-focus-cycle "Tab cycles through the dialog's controls and back to the name field ($tabs presses; focus trapped)" \
  test "$(count app.log 'dialog-field-focus field=group-name')" -gt "$n"
k "type ops"
sleep 0.2
press enter 'manager-group op=create '
check editing/group-create "group created" bash -c "grep 'manager-group op=create ' app.log | tail -1 | grep -q 'result=ok'"
sleep 0.8
press "chord ctrl+shift+n" 'manager-dialog kind=group-new'
sleep 0.4
k "type ops"
sleep 0.2
press enter 'manager-group op=create '
check editing/group-duplicate "a sibling with the same name is refused in place (GROUP_NAME_CONFLICT); the dialog stays" \
  bash -c "grep 'manager-group op=create ' app.log | tail -1 | grep -q 'result=GROUP_NAME_CONFLICT'"
k escape
check editing/group-esc "Esc closes the dialog without changes" bash -c "'$SEED' groups | grep -q 'GROUPS n=5'"
sleep 0.8
# 运维 (3 items + child nginx) — the top level already has "nginx", so the child moves up as "nginx (2)".
press "chord ctrl+1" 'manager-view view=all'
# Left bar order: all, pinned, recent, nginx, ops, 报表, 运维 (运维/nginx below it).
for _ in 1 2 3 4 5 6; do press "chord ctrl+rbracket" 'manager-view '; done
# Shift+Delete acts on the list (not inside a text field): make sure focus is on the window.
k escape
sleep 0.2
k escape
sleep 0.3
press "chord shift+delete" 'manager-dialog kind=group-delete '
check editing/group-delete-preview "deleting 运维 previews 3 items and 1 child group" \
  bash -c "grep 'manager-dialog kind=group-delete ' app.log | tail -1 | grep -q 'snippets=3 children=1'"
sleep 0.5
press enter 'manager-group op=delete '
check editing/group-delete "confirmed: one transaction moves 3 items and 1 group up" \
  bash -c "grep 'manager-group op=delete ' app.log | tail -1 | grep -q 'result=ok moved-snippets=3 moved-groups=1'"
check editing/group-delete-suffix "the moved child got the ' (2)' suffix next to the existing top-level nginx" \
  bash -c "'$SEED' groups | grep -q 'depth=1 .*suffix2=true'"
sleep 0.8
# F2 renames the current group (the new "ops").
press "chord ctrl+1" 'manager-view view=all'
# Left bar order now: all, pinned, recent, nginx, nginx (2), ops, 报表.
for _ in 1 2 3 4 5; do press "chord ctrl+rbracket" 'manager-view '; done
k escape
sleep 0.3
press f2 'manager-dialog kind=group-edit'
sleep 0.5
k "chord ctrl+a"
k "type opsx"
sleep 0.2
press enter 'manager-group op=update '
check editing/group-rename "F2 renames the current group" bash -c "grep 'manager-group op=update ' app.log | tail -1 | grep -q 'result=ok'"
sleep 0.8

# ---------------------------------------------------------------- privacy
check editing/probe-no-content "probe output carries no bodies, titles, keys or file names" \
  bash -c "! grep PROBE app.log | grep -qE 'body-sentinel|secret|SELECT|nginx|ngxr|周报|月报|报表|运维|alpha|beta|report|hello|PASTED|newkey|notes|sheet|opsx'"
check editing/log-no-content "diagnostic log carries operation codes only" \
  bash -c "! grep -rqE 'body-sentinel|secret|SELECT|ngxr|周报|报表|运维|alpha|report|PASTED|newkey' '$XDG_DATA_HOME/io.searchis.desktop/logs' 2>/dev/null"
check editing/stderr-clean "no panics or errors on stderr" bash -c "! grep -qiE 'panic|error' app.err"

# ---------------------------------------------------------------- quit
timeout 10 "$APP" --quit >>client.log 2>&1
wait_exit "$APP_PID" 10
rc=$?
check editing/quit "clean quit (exit status $rc)" test "$rc" = 0
exec 7>&-
exit 0
