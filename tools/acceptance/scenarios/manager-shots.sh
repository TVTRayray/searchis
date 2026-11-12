#!/usr/bin/env bash
# Evidence screenshots of the gpui manager window (G5a) inside the nested KWin, light and dark: the sensitive
# snippet selected (first row by update time; body hidden), the file template and the "重载 Nginx 配置" text
# snippet selected, with the left bar and list. Captured with spectacle through KWin's ScreenShot2.
# Output: $SHOTS_DIR/manager-{sensitive,file-template,text-snippet}-{light,dark}.png
# (names follow artifacts/phase11/reference/). Run with: run.sh --only mshots
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation mshots
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"
OUT="${SHOTS_DIR:-$WORK/shots}"
mkdir -p "$OUT"

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5
"$SEED" sample >seed.log 2>&1 && "$SEED" onboarded >>seed.log 2>&1
count() { grep -cE -- "$2" "$1" 2>/dev/null || true; }

shoot() { # <name>
  timeout 15 spectacle -b -n -f -o "$OUT/$1.png" >>spectacle.log 2>&1
  check "mshots/$1" "captured $1.png" test -s "$OUT/$1.png"
}

for theme in light dark; do
  "$SEED" theme "$theme" >>seed.log 2>&1
  "$APP" --background >"app-$theme.log" 2>&1 &
  pid=$!
  wait_for "app-$theme.log" ' ready$' 15
  timeout 10 "$APP" --show-manager >/dev/null 2>&1
  wait_for "app-$theme.log" 'manager-library ' 10
  sleep 1.2
  shoot "manager-sensitive-$theme"
  echo down >&7
  sleep 0.8
  shoot "manager-file-template-$theme"
  for _ in 1 2 3 4; do echo down >&7; sleep 0.15; done
  sleep 0.6
  shoot "manager-text-snippet-$theme"
  timeout 10 "$APP" --quit >/dev/null 2>&1
  wait_exit "$pid" 10 >/dev/null
done
exec 7>&-
exit 0
