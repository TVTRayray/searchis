#!/usr/bin/env bash
# IME session (fcitx5 + Rime from a read-only COPY of the user's data, started by KWin):
# the resident paste device's warm-up must not toggle the input method's Chinese mode.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation ime

mkfifo keys.fifo app.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5
k() { echo "$1" >&7; sleep "$2"; }

sleep "${IME_STARTUP_WAIT:-13}" # fcitx5 + Rime become ready ~10 s after start in nested KWin
start_target target-ime.out
sleep 3
k "type nihao" 0.5
k space 0.8 # control: Chinese mode commits 你好

"$BIN/searchis-accept-probe" app <app.fifo >app.log 2>app.err &
app=$!
exec 8>app.fifo
wait_for app.log '^APP_READY' 5
check ime/paster-ready "app created + warmed its fake_input device while the IME was active" \
  grep -q '^APP_READY paster=Ready' app.log
sleep 0.5

k "type nihao" 0.5
k space 0.8 # must still commit 你好 (a key-based warm-up such as Shift would switch to English)
k enter 0.5
wait_exit "$TARGET_PID" 5
got=$(cat target-ime.out)
check ime/control "IME commits Chinese before the app starts" bash -c "[[ \"$got\" == 你好* ]]"
check ime/warmup-keeps-mode "after app warm-up 'nihao'+space still commits 你好 (got '$got')" test "$got" = 你好你好

# Negative control: a bare Shift tap (what a key-based warm-up would send) toggles Rime to
# English, proving the check above can detect a regression. Depends on the user's fcitx5/Rime
# switch-key config, so a non-toggle is recorded as a NOTE instead of a failure.
start_target target-shift.out
sleep 3
k tap-shift 0.5
k "type nihao" 0.5
k space 0.5
k enter 0.5
wait_exit "$TARGET_PID" 5
shift_got=$(cat target-shift.out)
if [[ "$shift_got" == nihao* ]]; then
  pass ime/negative-control "a bare Shift tap switches to English (got '$shift_got'), so the warm-up check is discriminating"
else
  note ime/negative-control "Shift did not toggle the IME with this fcitx5/Rime config (got '$shift_got')"
fi
k tap-shift 0.3

echo quit >&8
exec 8>&- 7>&-
wait_exit "$app" 5
