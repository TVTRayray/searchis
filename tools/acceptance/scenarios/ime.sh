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

# ---------------------------------------------------------------- G4: quick search under composition
# The real searchis app (release) in the same fcitx5/Rime session: while Rime is composing, Enter
# belongs to the input method (commits the raw letters) and must not trigger a result action;
# the next Enter copies the matching snippet (PRD E-16, System Spec AC-12 regression).
# Runs before the Shift negative control below, which leaves Rime in English mode; the probe app
# is stopped first because it owns the single-instance socket.
echo quit >&8
exec 8>&-
wait_exit "$app" 5
export SEARCHIS_ACCEPTANCE_PROBE=1
count() { grep -cE -- "$2" "$1" 2>/dev/null || true; }
"$BIN/searchis-accept-seed" snippet nihao ime-check >seed.log 2>&1
"$APP_BIN" --background >qs.log 2>qs.err &
qs=$!
wait_for qs.log ' ready$' 15
timeout 10 "$APP_BIN" --toggle >/dev/null 2>&1
wait_for qs.log 'quick-search-focused ' 5 && wait_for qs.log 'quick-search-results ' 5
check ime/qs-open "quick search overlay focused with fcitx5 running" grep -q 'quick-search-focused ' qs.log
sleep 1 # fcitx5 attaches to the newly focused text input
# Control: the IME composes in the overlay (nihao + space commits 你好, query length 2).
k "type nihao" 0.8
k space 0.8
check ime/qs-ime-active "fcitx5/Rime composes in the overlay: 'nihao'+space committed 2 characters" \
  bash -c "grep -E 'quick-search-query len=' qs.log | tail -1 | grep -q 'len=2$'"
k backspace 0.2
k backspace 0.5
k "type nihao" 0.8
k enter 0.8 # Rime: Enter commits the raw input "nihao"
check ime/qs-enter-composing "Enter during composition: no result action, overlay still open" \
  bash -c "! grep -qE 'quick-search-(action|closed) ' qs.log"
check ime/qs-committed "the input method committed the raw letters into the query (length 5)" \
  bash -c "grep -E 'quick-search-query len=' qs.log | tail -1 | grep -q 'len=5$'"
sleep 0.5
k enter 0.8
check ime/qs-enter-after-commit "the next Enter (no composition) copies the selected snippet" \
  wait_for qs.log 'quick-search-action action=copy-text result=copied' 5
check ime/qs-clipboard "clipboard holds that snippet" test "$(timeout 5 wl-paste -n 2>/dev/null)" = ime-check
# ---------------------------------------------------------------- G5b: Chinese input in the manager form and code editor
# Ctrl+N form: the title input and the gpui-kit code editor accept Rime commits; while composing, Esc belongs to
# the input method (the editor's Tab-release Esc must not fire).
timeout 10 "$APP_BIN" --new-snippet >/dev/null 2>&1
wait_for qs.log 'manager-field-focus field=key' 8
sleep 1
k tab 0.5
k "type nihao" 0.8
k space 0.8
check ime/form-title "Rime commits 你好 into the title input (2 characters)" \
  bash -c "grep 'manager-form-input field=title' qs.log | tail -1 | grep -q 'len=2$'"
k tab 0.5
k "type nihao" 0.8
k space 0.8
check ime/editor-commit "Rime commits 你好 into the code editor (6 UTF-8 bytes)" \
  bash -c "grep 'manager-form-input field=editor' qs.log | tail -1 | grep -q 'len=6$'"
k "type nihao" 0.8
k escape 0.8
check ime/editor-escape-composing "Esc during composition goes to the input method, not to the editor's Tab release" \
  bash -c "! grep -q 'manager-editor-escape' qs.log"
check ime/editor-composition-cancelled "the cancelled composition left the body unchanged (6 bytes)" \
  bash -c "grep 'manager-form-input field=editor' qs.log | tail -1 | grep -q 'len=6$'"
timeout 10 "$APP_BIN" --quit >/dev/null 2>&1
wait_exit "$qs" 10 >/dev/null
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


exec 7>&-
