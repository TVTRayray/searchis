#!/usr/bin/env bash
# Runs the spike end-to-end inside a private D-Bus session and a headless nested
# KWin (kwin_wayland --virtual). Nothing touches the real desktop session:
# own Wayland socket, own D-Bus, own XDG_DATA_HOME (for the fake_input grant).
#
# Usage: spike/gpui-wayland/run-isolated.sh [cycles]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bin="${SPIKE_BIN:-$here/target/debug/searchis-gpui-spike}"
cycles="${1:-2}"
[[ -x "$bin" ]] || { echo "build first: cargo build (in $here)"; exit 2; }

work="$(mktemp -d -t searchis-spike.XXXXXX)"
mkdir -p "$work/data/applications"
cat >"$work/data/applications/searchis-spike.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Searchis Spike
Exec=$bin
NoDisplay=true
X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input
EOF

socket="searchis-spike-$$"
cat >"$work/scenario.sh" <<EOF
#!/usr/bin/env bash
set -u
export WAYLAND_DISPLAY=$socket
unset DISPLAY
cd "$work"
mkfifo keys.fifo
# Long-lived test keyboard, created before any window (like a physical keyboard).
"$bin" driver <keys.fifo >inject.log 2>&1 & driver=\$!
exec 9>keys.fifo
sleep 1
"$bin" target >target.log 2>target.err & target=\$!
sleep 2.5
RUST_LOG=${SPIKE_LOG:-warn} "$bin" popup --cycles $cycles >popup.log 2>popup.err & popup=\$!
for i in \$(seq 1 $cycles); do
  sleep 2.5
  echo "type hello\$i" >&9
  sleep 0.3
  echo "enter" >&9
  sleep 0.8
  ps -o rss= -p \$popup,\$target >>rss.log; { echo "--- cycle \$i"; timeout 2 wl-paste --list-types; echo "html: \$(timeout 2 wl-paste -t text/html)"; } >>clipboard.log 2>&1
done
wait \$popup || true
sleep 0.5
exec 9>&-
kill \$target \$driver 2>/dev/null || true
EOF
chmod +x "$work/scenario.sh"

echo "spike: work dir $work"
# Own XDG_CONFIG_HOME too: otherwise nested KWin reads the real kwinrc and
# launches the user's input method inside the test session.
mkdir -p "$work/config"
env -u WAYLAND_DISPLAY -u DISPLAY -u GTK_IM_MODULE -u QT_IM_MODULE -u XMODIFIERS \
  XDG_DATA_HOME="$work/data" XDG_CONFIG_HOME="$work/config" \
  timeout 90 dbus-run-session -- \
  kwin_wayland --virtual --socket "$socket" --width 1280 --height 800 \
    --no-lockscreen --no-global-shortcuts --no-kactivities \
    --exit-with-session "$work/scenario.sh" >"$work/kwin.log" 2>&1 || echo "kwin exit=$?"

for f in target popup inject clipboard rss; do
  echo "===== $f"; cat "$work/$f.log" 2>/dev/null || true
done
echo "===== popup.err (tail)"; tail -15 "$work/popup.err" 2>/dev/null || true
echo "===== target.err (tail)"; tail -8 "$work/target.err" 2>/dev/null || true
