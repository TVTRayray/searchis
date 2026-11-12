#!/usr/bin/env bash
# G3 app-shell 3.1: capture the Tauri reference screenshots (light + dark) used as the visual baseline
# for the gpui slices. Everything runs on a private X display (Xvfb) with a private D-Bus session,
# kwin_x11 on that display, and private XDG_CONFIG_HOME / XDG_DATA_HOME / XDG_RUNTIME_DIR; the real
# desktop (Wayland socket, DISPLAY, session bus, data dirs) is never touched. Input (clicks, keys) is
# sent with xdotool to the private display only.
#
# Usage: tools/acceptance/reference-shots.sh <tauri-binary> [out-dir]
#   <tauri-binary>  a Tauri build with the frontend embedded (custom-protocol), e.g.
#                   TAURI_CONFIG='{"build":{"frontendDist":"<dist>"}}' \
#                     cargo build --release --features tauri/custom-protocol   (in src-tauri/)
#   out-dir         default: artifacts/phase11/reference
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
tauri_bin="$(realpath "${1:?usage: reference-shots.sh <tauri-binary> [out-dir]}")"
out="$(realpath -m "${2:-$root/artifacts/phase11/reference}")"
for tool in xvfb-run kwin_x11 dbus-run-session xdotool import; do
  command -v "$tool" >/dev/null || { echo "missing prerequisite: $tool" >&2; exit 2; }
done
(cd "$root" && cargo build -q -p searchis-acceptance --bin searchis-accept-seed)
seed="$root/target/debug/searchis-accept-seed"
mkdir -p "$out"
work="$(mktemp -d -t searchis-shots.XXXXXX)"
echo "reference-shots: work dir $work"

for theme in light dark; do
  dir="$work/$theme"
  mkdir -p "$dir/config" "$dir/data" "$dir/runtime"
  chmod 700 "$dir/runtime"
  env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DISPLAY -u DBUS_SESSION_BUS_ADDRESS \
    -u XMODIFIERS -u GTK_IM_MODULE -u QT_IM_MODULE -u SESSION_MANAGER \
    XDG_CONFIG_HOME="$dir/config" XDG_DATA_HOME="$dir/data" XDG_RUNTIME_DIR="$dir/runtime" \
    XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 WEBKIT_DISABLE_COMPOSITING_MODE=1 \
    THEME="$theme" WORK="$dir" OUT="$out" TAURI_BIN="$tauri_bin" SEED="$seed" \
    timeout 240 xvfb-run -a -s '-screen 0 1440x960x24' dbus-run-session -- \
    bash "$here/scenarios/reference-shots.sh" >"$dir/session.log" 2>&1 \
    || { echo "session $theme failed, see $dir/session.log" >&2; tail -20 "$dir/session.log" >&2; exit 1; }
  echo "theme $theme: $(grep -c '^SHOT ' "$dir/session.log") screenshots"
done
ls -1 "$out"
