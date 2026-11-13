#!/usr/bin/env bash
# G6 evidence screenshots inside the nested KWin, light and dark: the settings view at each section, the shortcut
# dialog, the backup dialogs and the six wizard steps. Captured with spectacle through KWin's ScreenShot2.
# Output: $SHOTS_DIR/settings-<name>-{light,dark}.png and onboarding-<n>-<step>-{light,dark}.png.
# Run with: run.sh --only sshots
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation sshots
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"
OUT="${SHOTS_DIR:-$WORK/shots}"
mkdir -p "$OUT"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5
k() { echo "$1" >&7; }
send() { timeout 10 "$APP" "$@" >>client.log 2>&1; }
shoot() { # <name>
  timeout 15 spectacle -b -n -f -o "$OUT/$1.png" >>spectacle.log 2>&1
  check "sshots/$1" "captured $1.png" test -s "$OUT/$1.png"
}
wait_count() { local i; for ((i = 0; i < ${4:-5} * 50; i++)); do (($(grep -cE -- "$2" "$1" 2>/dev/null || true) >= $3)) && return 0; sleep 0.02; done; return 1; }
btabs() { local i; for ((i = 0; i < $1; i++)); do k "chord shift+tab"; sleep 0.15; done; }
# advance <log> <step>: "下一步" through the keyboard (Shift+Tab wraps to the last control) and wait for the step.
advance() { btabs 1; k enter; wait_count "$1" "onboarding-step step=$2" 1 8; sleep 0.9; }

for theme in light dark; do
  # Fresh profile per theme: the wizard needs an incomplete onboarding state and its demo key must be free.
  rm -rf "$XDG_DATA_HOME/io.searchis.desktop" "$XDG_CONFIG_HOME/io.searchis.desktop"
  "$SEED" theme "$theme" >>seed.log 2>&1
  log="app-$theme.log"
  "$APP" --background >"$log" 2>&1 &
  pid=$!
  wait_for "$log" ' ready$' 15
  send --show-manager
  wait_for "$log" 'onboarding-step step=1' 10
  sleep 1.2
  shoot "onboarding-1-welcome-$theme"
  advance "$log" 2
  shoot "onboarding-2-shortcut-$theme"
  advance "$log" 3
  sleep 0.6
  shoot "onboarding-3-environment-$theme"
  advance "$log" 4
  shoot "onboarding-4-create-$theme"
  advance "$log" 5
  k "type hello-searchis"; k enter; sleep 0.8
  shoot "onboarding-5-drill-$theme"
  advance "$log" 6
  shoot "onboarding-6-done-$theme"
  btabs 1; k enter
  wait_for "$log" 'onboarding-complete action=finish result=ok' 5
  sleep 0.8
  "$SEED" many 6 >>seed.log 2>&1
  send --settings
  wait_for "$log" 'settings-opened ' 10
  sleep 1.2
  shoot "settings-top-$theme"
  k "chord ctrl+slash"; sleep 0.8
  shoot "settings-shortcut-dialog-$theme"
  k escape; sleep 0.8
  # Section navigation by clicking the left bar (window client area is centred at 90,20 in the 1280x800 output).
  for entry in "appearance 210" "files 246" "data 282" "backup 318" "about 354"; do
    set -- $entry
    k "click 190 $2"; sleep 1.0
    shoot "settings-$1-$theme"
  done
  send --quit
  wait_exit "$pid" 10 >/dev/null
done
exec 7>&-
exit 0
