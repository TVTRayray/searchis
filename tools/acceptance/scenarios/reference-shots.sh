#!/usr/bin/env bash
# Runs inside tools/acceptance/reference-shots.sh: private Xvfb display + private D-Bus session.
# Env: THEME (light|dark), WORK, OUT, TAURI_BIN, SEED.
set -u
cd "$WORK"
[[ "$DISPLAY" == :* && "$XDG_CONFIG_HOME" == "$WORK"/* && -z "${WAYLAND_DISPLAY:-}" ]] \
  || { echo "isolation check failed" >&2; exit 1; }

kwin_x11 --replace >kwin.log 2>&1 &
sleep 2

"$SEED" sample && "$SEED" onboarded && "$SEED" theme "$THEME" || { echo "seed failed" >&2; exit 1; }

# shot <name> <window-id|root>: save a PNG named <window>-<state>-<theme>.png
shot() {
  local file="$OUT/$1-$THEME.png"
  sleep "${SETTLE:-1.2}"
  if [[ "$2" == root ]]; then import -window root "$file"; else import -window "$2" "$file"; fi
  echo "SHOT $file"
}
# window_id <exact title>
window_id() {
  local i id
  for i in $(seq 1 100); do
    id=$(xdotool search --onlyvisible --name "^$1\$" 2>/dev/null | head -1)
    [[ -n "$id" ]] && { echo "$id"; return 0; }
    sleep 0.1
  done
  return 1
}
# click <window> <x> <y>: window-relative left click
click() {
  xdotool mousemove --window "$1" "$2" "$3" click 1
  sleep 0.4
}

"$TAURI_BIN" >app.log 2>&1 &
APP=$!
main=$(window_id Searchis) || { echo "manager window not shown" >&2; exit 1; }
xdotool windowmove "$main" 40 40
sleep 2.5

if [[ -n "${EXPLORE:-}" ]]; then
  shot explore-manager "$main"
  kill "$APP"; exit 0
fi

source "$(dirname "$0")/reference-shots.steps.sh"
kill "$APP" 2>/dev/null
wait "$APP" 2>/dev/null
exit 0
