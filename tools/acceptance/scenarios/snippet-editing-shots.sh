#!/usr/bin/env bash
# Evidence screenshots of the G5b right pane inside the nested KWin, light and dark: the bash snippet form with the
# code editor (ngxr), the masked sensitive snippet (pw), the file template detail (周报模板) and the new-group dialog.
# Captured with spectacle through KWin's ScreenShot2. Output: $SHOTS_DIR/editing-<name>-{light,dark}.png.
# Run with: run.sh --only eshots
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation eshots
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"
OUT="${SHOTS_DIR:-$WORK/shots}"
mkdir -p "$OUT"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5
"$SEED" editing >seed.log 2>&1 && "$SEED" onboarded >>seed.log 2>&1
k() { echo "$1" >&7; }

shoot() { # <name>
  timeout 15 spectacle -b -n -f -o "$OUT/$1.png" >>spectacle.log 2>&1
  check "eshots/$1" "captured $1.png" test -s "$OUT/$1.png"
}
find_item() { # <query>
  k "chord ctrl+f"; sleep 0.2; k "chord ctrl+a"; k "type $1"; sleep 1.2
}

for theme in light dark; do
  "$SEED" theme "$theme" >>seed.log 2>&1
  "$APP" --background >"app-$theme.log" 2>&1 &
  pid=$!
  wait_for "app-$theme.log" ' ready$' 15
  timeout 10 "$APP" --show-manager >/dev/null 2>&1
  wait_for "app-$theme.log" 'manager-library ' 10
  sleep 1
  find_item ngxr
  shoot "editing-text-snippet-$theme"
  find_item pw
  shoot "editing-sensitive-$theme"
  find_item weekly
  shoot "editing-file-template-$theme"
  k escape; sleep 0.2; k escape; sleep 0.3
  k "chord ctrl+shift+n"; sleep 0.8
  shoot "editing-group-dialog-$theme"
  k escape; sleep 0.6
  timeout 10 "$APP" --quit >/dev/null 2>&1
  wait_exit "$pid" 10 >/dev/null
done
exec 7>&-
exit 0
