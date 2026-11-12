#!/usr/bin/env bash
# Evidence screenshots of the gpui quick search (G4) inside the nested KWin, light and dark:
# the empty-query result list (pinned + all results) and a file-template selection with its footer
# hints. Captured with spectacle through KWin's ScreenShot2 (spectacle's own .desktop authorizes it).
# Output: $SHOTS_DIR/quick-search-{light,dark}{,-file}.png. Run with: run.sh --only shots
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation shots
export SEARCHIS_ACCEPTANCE_PROBE=1
APP="$APP_BIN"
SEED="$BIN/searchis-accept-seed"
OUT="${SHOTS_DIR:-$WORK/shots}"
mkdir -p "$OUT" fixtures

mkfifo keys.fifo
"$BIN/searchis-accept-driver" <keys.fifo >driver.log 2>&1 &
exec 7>keys.fifo
wait_for driver.log '^DRIVER_READY' 5
"$SEED" sample >seed.log 2>&1 && "$SEED" quick "$WORK/fixtures" >>seed.log 2>&1
count() { grep -cE -- "$2" "$1" 2>/dev/null || true; }

shoot() { # <theme> <suffix>
  local name="quick-search-$1$2.png"
  timeout 15 spectacle -b -n -f -o "$OUT/$name" >>spectacle.log 2>&1
  check "shots/$1$2" "captured $name" test -s "$OUT/$name"
}

for theme in light dark; do
  "$SEED" theme "$theme" >>seed.log 2>&1
  "$APP" --background >"app-$theme.log" 2>&1 &
  pid=$!
  wait_for "app-$theme.log" ' ready$' 15
  timeout 10 "$APP" --toggle >/dev/null 2>&1
  wait_for "app-$theme.log" 'quick-search-focused ' 5 && wait_for "app-$theme.log" 'quick-search-results ' 5
  sleep 0.8
  shoot "$theme" ""
  echo "type q" >&7
  sleep 0.5
  echo down >&7
  sleep 0.6
  shoot "$theme" "-file"
  timeout 10 "$APP" --quit >/dev/null 2>&1
  wait_exit "$pid" 10 >/dev/null
done
exec 7>&-
exit 0
