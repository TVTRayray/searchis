#!/usr/bin/env bash
# G6 first-run wizard nested session: the real `searchis` binary (release) with a fresh private profile (no
# onboardingCompletedAt). Covers FR-ONB-01～03 / AC-15: six steps, the environment check showing values measured by
# the platform layer (compared here with independent measurements from the same session), creating the first snippet,
# the search drill, completion written only after step 6 or an explicit skip, and resuming at the last step after a
# crash (SIGKILL). Probe lines carry step numbers, result codes and booleans only.
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation onboarding
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5 || fail onboarding/driver "driver keyboard not ready: $(cat driver.log)"

count() { grep -cE -- "$2" "$1" 2>/dev/null || true; }
k() { echo "$1" >&7; }
send() { timeout 10 "$APP" "$@" >>client.log 2>&1; }
setting() { "$SEED" show-settings 2>&1 | sed -E 's/.*[ ]'"$1"'=([^ ]*).*/\1/'; }
wait_count() {
  local i
  for ((i = 0; i < ${4:-5} * 50; i++)); do
    (($(count "$1" "$2") >= $3)) && return 0
    sleep 0.02
  done
  return 1
}
# Shift+Tab from the window root / the first input wraps to the last control: 下一步 (1), 跳过向导 (2), 上一步 (3).
btabs() { local i; for ((i = 0; i < $1; i++)); do k "chord shift+tab"; sleep 0.15; done; }
# advance <regex>: click "下一步" with the keyboard and wait for one more matching probe line.
advance() {
  local n
  n=$(count app.log "$1")
  btabs 1
  k enter
  wait_count app.log "$1" $((n + 1)) 8
}

# Fresh profile: no database rows at all, wizard not completed.
"$APP" --background >app.log 2>app.err &
APP_PID=$!
check onboarding/startup "resident process ready" wait_for app.log ' ready$' 15
send --show-manager
check onboarding/route "the default manager entry shows the wizard while onboarding is incomplete" \
  wait_for app.log 'manager-route route=onboarding' 8
check onboarding/step1 "wizard starts at step 1" wait_for app.log 'onboarding-step step=1' 5
check onboarding/not-completed "nothing is written as completed yet" \
  bash -c "[[ \"\$('$SEED' show-settings 2>&1)\" == *onboarding=none* ]]"
sleep 0.6

# ---------------------------------------------------------------- step 2: global shortcut (invalid value keeps the old one)
advance 'onboarding-step step=2'
check onboarding/step2 "step 2 (global shortcut) reached" wait_for app.log 'onboarding-step step=2' 3
check onboarding/progress-saved "the step is written as a pending 'step:2' (not as completed)" \
  bash -c "for i in \$(seq 1 40); do [[ \"\$('$SEED' show-settings 2>&1)\" == *onboarding=step:2* ]] && exit 0; sleep 0.1; done; exit 1"
k "chord ctrl+a"
k "type banana"
k enter
check onboarding/shortcut-invalid "an invalid shortcut is refused and the old one is kept" \
  bash -c "for i in \$(seq 1 60); do grep 'onboarding-shortcut result=' app.log | tail -1 | grep -qv 'result=ok' && [[ \"\$('$SEED' show-settings 2>&1)\" == *shortcut=Alt+O* ]] && exit 0; sleep 0.1; done; exit 1"
k "chord ctrl+a"
k "type Ctrl+Alt+K"
k enter
check onboarding/shortcut-change "a valid shortcut is registered and saved" \
  bash -c "for i in \$(seq 1 60); do grep -q 'onboarding-shortcut result=ok' app.log && [[ \"\$('$SEED' show-settings 2>&1)\" == *shortcut=Ctrl+Alt+K* ]] && exit 0; sleep 0.1; done; exit 1"

# ---------------------------------------------------------------- back and forth keeps the step
n=$(count app.log 'onboarding-step step=1')
btabs 3
k enter
check onboarding/previous "上一步 returns to step 1" wait_count app.log 'onboarding-step step=1' $((n + 1)) 5
sleep 0.4
advance 'onboarding-step step=2'
sleep 0.4

# ---------------------------------------------------------------- step 3: environment check shows measured values
advance 'onboarding-step step=3'
check onboarding/step3 "step 3 (environment check) reached" wait_for app.log 'onboarding-step step=3' 3
check onboarding/env-measured "the platform layer reported its measurements" wait_for app.log 'onboarding-env distro=' 8
line=$(grep 'onboarding-env ' app.log | tail -1)
measured() { sed -E "s/.* $1=([^ ]*).*/\1/" <<<"$line"; }
distro_id=$(. /etc/os-release && echo "$ID")
check onboarding/env-distro "distribution id equals /etc/os-release ($distro_id)" test "$(measured distro)" = "$distro_id"
check onboarding/env-session "session type equals the nested session (wayland)" test "$(measured session)" = "wayland"
if busctl --user list 2>/dev/null | grep -q StatusNotifierWatcher; then tray=true; else tray=false; fi
check onboarding/env-tray "tray availability equals the D-Bus StatusNotifierWatcher presence ($tray)" test "$(measured tray)" = "$tray"
if busctl --user status org.kde.kglobalaccel >/dev/null 2>&1; then kga=true; else kga=false; fi
check onboarding/env-kglobalaccel "KGlobalAccel availability equals the D-Bus service presence ($kga)" test "$(measured kglobalaccel)" = "$kga"
check onboarding/env-fake-input "fake_input is reported from the live injection device (the driver keyboard works here)" \
  test "$(measured fake-input)" = "true"
check onboarding/env-baseline "baseline verdict is consistent with the measurements" \
  test "$(measured baseline)" = "$([[ "$distro_id" == arch ]] && echo true || echo false)"

# ---------------------------------------------------------------- step 4: create the first snippet
advance 'onboarding-step step=4'
check onboarding/step4 "step 4 (first snippet) reached" wait_for app.log 'onboarding-step step=4' 3
sleep 0.5
advance 'onboarding-step step=5'
check onboarding/create "the first snippet was created (core create, ok)" wait_for app.log 'onboarding-create result=ok' 5
check onboarding/created-in-db "the demo snippet exists in the database" bash -c "'$SEED' dump hello-searchis >/dev/null 2>&1"

# ---------------------------------------------------------------- step 5: drill; crash; resume at step 5
sleep 0.4
k "type nope"
k enter
check onboarding/drill-miss "a wrong key does not succeed" wait_for app.log 'onboarding-drill matched=false' 3
k "chord ctrl+a"
k "type hello-searchis"
k enter
check onboarding/drill-hit "typing the created key and Enter succeeds" wait_for app.log 'onboarding-drill matched=true' 3
check onboarding/progress-step5 "progress 'step:5' is stored" \
  bash -c "for i in \$(seq 1 40); do [[ \"\$('$SEED' show-settings 2>&1)\" == *onboarding=step:5* ]] && exit 0; sleep 0.1; done; exit 1"
kill -9 "$APP_PID" 2>/dev/null
wait "$APP_PID" 2>/dev/null
rm -f "$XDG_RUNTIME_DIR/searchis.sock" "$XDG_RUNTIME_DIR/searchis.lock" 2>/dev/null
"$APP" --background >>app.log 2>>app.err &
APP_PID=$!
sleep 1
wait_count app.log ' ready$' 2 15
n=$(count app.log 'onboarding-step step=5')
send --show-manager
check onboarding/resume "after a crash the wizard resumes at the last step (5)" \
  wait_count app.log 'onboarding-step step=5' $((n + 1)) 8
check onboarding/resume-not-complete "a crash did not mark the wizard as completed" \
  bash -c "[[ \"\$('$SEED' show-settings 2>&1)\" == *onboarding=step:5* ]]"
sleep 0.6

# ---------------------------------------------------------------- step 6 and completion
advance 'onboarding-step step=6'
check onboarding/step6 "step 6 (done) reached" wait_for app.log 'onboarding-step step=6' 3
sleep 0.4
btabs 1
k enter
check onboarding/finish "completing step 6 writes the completion state" wait_for app.log 'onboarding-complete action=finish result=ok' 5
check onboarding/library "after finishing the manager shows the library" wait_for app.log 'manager-route route=library' 5
check onboarding/completed-stored "onboardingCompletedAt is a timestamp, not a step marker" \
  bash -c "v=\$('$SEED' show-settings 2>&1 | sed -E 's/.*onboarding=([^ ]*).*/\1/'); [[ \"\$v\" != none && \"\$v\" != step:* ]]"
send --quit
wait_exit "$APP_PID" 10 >/dev/null
"$APP" --background >>app.log 2>>app.err &
APP_PID=$!
sleep 1
wait_count app.log ' ready$' 3 15
n=$(count app.log 'manager-route route=library')
send --show-manager
check onboarding/no-repeat "a restart after completion opens the library, not the wizard" \
  wait_count app.log 'manager-route route=library' $((n + 1)) 8
check onboarding/no-repeat-step "no wizard step was shown again" test "$(count app.log 'onboarding-step step=1')" = 2

# ---------------------------------------------------------------- explicit skip also completes
send --quit
wait_exit "$APP_PID" 10 >/dev/null
"$SEED" setting onboardingCompletedAt '"step:2"' >>seed.log 2>&1
"$APP" --background >>app.log 2>>app.err &
APP_PID=$!
sleep 1
wait_count app.log ' ready$' 4 15
n=$(count app.log 'onboarding-step step=2')
send --show-manager
check onboarding/skip-resume "a pending 'step:2' resumes at step 2" wait_count app.log 'onboarding-step step=2' $((n + 1)) 8
sleep 0.5
btabs 2
k enter
check onboarding/skip "跳过向导 writes the completion state" wait_for app.log 'onboarding-complete action=skip result=ok' 5
check onboarding/skip-stored "completed state is a timestamp after skipping" \
  bash -c "v=\$('$SEED' show-settings 2>&1 | sed -E 's/.*onboarding=([^ ]*).*/\1/'); [[ \"\$v\" != none && \"\$v\" != step:* ]]"

# ---------------------------------------------------------------- privacy
check onboarding/privacy-probe "probe log has no key, title or body of the demo snippet" \
  bash -c "! grep -qE 'hello-searchis|问候名片|很高兴认识你' app.log"
send --quit
wait_exit "$APP_PID" 10 >/dev/null
exec 7>&-
