#!/usr/bin/env bash
# Main nested session: capability, paste injection, multi-format read-back (incl. >10 MB),
# takeover release, single instance, ungranted-executable observation.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation main

mkfifo keys.fifo app.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5 || fail main/driver "driver keyboard not ready: $(cat driver.log)"

"$BIN/searchis-accept-probe" app <app.fifo >app.log 2>app.err &
APP_PID=$!
exec 8>app.fifo
wait_for app.log '^APP_READY' 5
check main/paster-ready "resident fake_input device created and warmed up at start" \
  grep -q '^APP_READY paster=Ready' app.log

# --- capability ---------------------------------------------------------------
echo caps >&8
wait_for app.log '^CAPS ' 10
caps=$(last_line app.log '^CAPS ' | cut -d' ' -f2-)
echo "$caps" >caps.json
for field in '"sessionType":"wayland"' '"layerShell":true' '"dataControl":true' \
  '"fakeInput":true' '"fakeInputMethod":"paster-probe"' '"plasmaVersion":"6'; do
  check "capability/${field%%:*}" "$field" grep -qF "$field" caps.json
done
check capability/kglobalaccel-reported "kglobalaccel is a real boolean (nested KWin runs with --no-global-shortcuts)" \
  grep -qE '"kglobalaccel":(true|false)' caps.json

# --- paste injection into a focused window ------------------------------------
start_target target-paste.out
sleep 3
echo "copy-text hello1" >&8
wait_for app.log '^COPY_TEXT ' 5
check paste/copy "clipboard write confirmed by compositor" grep -q '^COPY_TEXT ok' app.log
echo paste >&8
wait_for app.log '^PASTE ' 5
check paste/inject "fixed Ctrl+V reported success" grep -q '^PASTE ok' app.log
sleep 0.5
echo enter >&7
wait_exit "$TARGET_PID" 5
check paste/target-value "target input became 'hello1' (got '$(cat target-paste.out)')" \
  test "$(cat target-paste.out)" = hello1

# --- multi-format read-back ---------------------------------------------------
printf '<p>Searchis <b>多格式</b> 验收 &amp; html</p>' >fmt.html
echo "copy-formats $WORK/fmt.html" >&8
wait_for app.log '^COPY_FORMATS (ok|err)' 5
check formats/copy "set_formats confirmed" grep -q '^COPY_FORMATS ok' app.log
timeout 5 wl-paste --list-types >types.txt 2>types.err
for mime in 'text/html' 'text/plain' 'text/plain;charset=utf-8'; do
  check "formats/list-$mime" "wl-paste --list-types lists $mime" grep -qxF "$mime" types.txt
done
timeout 5 wl-paste -n -t text/html >fmt.out 2>fmt.err
check formats/html-bytes "text/html read back byte-identical" cmp -s fmt.html fmt.out

# --- > 10 MB payload ----------------------------------------------------------
head -c $((12 * 1024 * 1024)) /dev/urandom >big.html
echo "copy-formats $WORK/big.html" >&8
sleep 0.2
wait_for app.log '^COPY_FORMATS_BYTES 12582912' 10
t0=$(date +%s%N)
timeout 20 wl-paste -n -t text/html >big.out 2>big.err
t1=$(date +%s%N)
check formats/large-12MiB "12 MiB text/html read back intact in $(((t1 - t0) / 1000000)) ms" cmp -s big.html big.out

# --- takeover releases the data -------------------------------------------------
echo owned >&8
wait_for app.log '^CLIP_OWNED' 5
check takeover/owned-before "Searchis owns the selection" bash -c "tail -n 20 app.log | grep -q '^CLIP_OWNED true'"
printf 'other-owner' | timeout 5 wl-copy
check takeover/cancelled "cancelled event released the source" wait_for app.log '^CLIP_RELEASED' 5
timeout 5 wl-paste -n >takeover.out 2>/dev/null
check takeover/new-owner "clipboard now holds the other client's content" test "$(cat takeover.out)" = other-owner
timeout 5 wl-paste --list-types >types-after.txt 2>/dev/null
check takeover/old-not-served "old text/html no longer offered" bash -c "! grep -qxF text/html types-after.txt"
echo owned >&8
sleep 0.3
check takeover/owned-after "owns_selection() is false" bash -c "tail -n 1 app.log | grep -q '^CLIP_OWNED false'"

# --- single instance -------------------------------------------------------------
check ipc/socket-mode "socket is 0600" test "$(stat -c %a "$XDG_RUNTIME_DIR/searchis.sock")" = 600
"$BIN/searchis-accept-probe" send --toggle >send1.log; rc=$?
check ipc/forward-toggle "second process forwarded --toggle, exit $rc" test $rc -eq 0
check ipc/event-toggle "running instance received ToggleSearch" wait_for app.log '^EVENT ToggleSearch Ipc' 3
"$BIN/searchis-accept-probe" app </dev/null >app2.log 2>&1; rc=$?
check ipc/no-second-instance "second app refused to start (exit $rc)" grep -q '^APP_ALREADY_RUNNING' app2.log
"$BIN/searchis-accept-probe" send --quit >send2.log; rc=$?
check ipc/forward-quit "quit forwarded (exit $rc)" test $rc -eq 0
wait_exit "$APP_PID" 5
check ipc/socket-removed "socket removed after quit" test ! -e "$XDG_RUNTIME_DIR/searchis.sock"
"$BIN/searchis-accept-probe" send --toggle >send3.log; rc=$?
check ipc/no-instance "no instance → exit 2 so the caller starts one (exit $rc)" test $rc -eq 2

# stale socket left by a crashed instance
"$BIN/searchis-accept-probe" app </dev/null >crash.log 2>&1 &
crash_pid=$!
wait_for crash.log '^APP_READY' 5
kill -9 "$crash_pid"; wait "$crash_pid" 2>/dev/null
check ipc/stale-left "crashed instance left its socket file" test -S "$XDG_RUNTIME_DIR/searchis.sock"
exec 8>&-
mkfifo app3.fifo
"$BIN/searchis-accept-probe" app <app3.fifo >app3.log 2>&1 &
app3=$!
exec 8>app3.fifo
check ipc/stale-recovered "new instance cleaned the stale socket and started" wait_for app3.log '^APP_READY' 5
"$BIN/searchis-accept-probe" send --show-manager >send4.log; rc=$?
check ipc/forward-after-recover "forward after recovery (exit $rc)" test $rc -eq 0
check ipc/event-after-recover "recovered instance received ShowManager" wait_for app3.log '^EVENT ShowManager Ipc' 3
echo quit >&8
exec 8>&-
wait_exit "$app3" 5

# --- fake_input availability without a .desktop grant (platform fact) ------------
# Spec scenario "fake_input 不可用时退化" is evidenced by searchis-platform unit tests
# (paster::tests: not offered / connect failed / device lost + rebuild failed →
# X11_AUTOMATION_UNAVAILABLE, never success, re-detected on the next request). KWin 6.8.1 does
# not gate fake_input by .desktop X-KDE-Wayland-Interfaces, so an ungranted executable cannot
# be used to produce "unavailable" here; this block only records what KWin does (NOTE lines)
# and checks that copying never depends on injection.
mkdir -p unauth
cp "$BIN/searchis-accept-probe" unauth/searchis-accept-probe
"$WORK/unauth/searchis-accept-probe" caps >unauth-caps.log 2>&1
if grep -qF '"fakeInput":false' unauth-caps.log; then
  pass unauthorized/caps-fake-input "fake_input hidden from an executable without .desktop grant"
else
  note unauthorized/kwin-does-not-gate "KWin $(kwin_wayland --version 2>/dev/null | cut -d' ' -f2) offers fake_input without a .desktop grant (expected platform fact; degrade path covered by paster unit tests)"
fi
check unauthorized/caps-data-control "data-control available to the same executable" \
  grep -qF '"dataControl":true' unauth-caps.log
"$WORK/unauth/searchis-accept-probe" fallback fallback1 >fallback.log 2>&1 &
fb=$!
wait_for fallback.log '^FALLBACK_HOLDING' 5
timeout 5 wl-paste -n >fallback.out 2>/dev/null
check unauthorized/copy-first "clipboard written before any injection attempt" \
  bash -c "grep -q '^COPY_TEXT ok' fallback.log && test \"\$(cat fallback.out)\" = fallback1"
if grep -q '^PASTE err X11_AUTOMATION_UNAVAILABLE' fallback.log; then
  pass unauthorized/paste-error "inject reports X11_AUTOMATION_UNAVAILABLE, never success"
else
  note unauthorized/injection-accepted "ungranted executable: $(last_line fallback.log '^PASTE ') / $(last_line fallback.log '^PASTER_STATUS')"
fi
wait_exit "$fb" 6

exec 7>&-
sleep 0.3
