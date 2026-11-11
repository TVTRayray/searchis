#!/usr/bin/env bash
# Can the app raise its own background "manager" window from the popup?
# Private D-Bus + headless nested KWin, own XDG dirs.
#
#   t=0   app process opens manager toplevel
#   t=1   another app (target) opens on top and takes focus
#   t=3   app opens the layer-shell popup
#   t=5   driver types "m" + Enter -> popup closes, manager.activate_window()
# Pass: MANAGER_ACTIVE=true after the request, target BLURs.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bin="$here/target/debug/searchis-gpui-spike"
[[ -x "$bin" ]] || { echo "build first"; exit 2; }

work="$(mktemp -d -t searchis-spike-act.XXXXXX)"
mkdir -p "$work/data/applications" "$work/config"
cat >"$work/data/applications/searchis-spike.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Searchis Spike
Exec=$bin
NoDisplay=true
X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input
EOF

socket="searchis-spike-act-$$"
cat >"$work/scenario.sh" <<EOF
#!/usr/bin/env bash
set -u
export WAYLAND_DISPLAY=$socket
unset DISPLAY
cd "$work"
mkfifo keys.fifo
"$bin" driver <keys.fifo >inject.log 2>&1 & driver=\$!
exec 9>keys.fifo
sleep 1
SPIKE_MANAGER=1 "$bin" popup >popup.log 2>popup.err & popup=\$!
sleep 1
"$bin" target >target.log 2>target.err & target=\$!
sleep 4
echo "type m" >&9; sleep 0.3; echo "enter" >&9
wait \$popup || true
exec 9>&-
kill \$target \$driver 2>/dev/null || true
EOF
chmod +x "$work/scenario.sh"

echo "spike-activate: work dir $work"
env -u WAYLAND_DISPLAY -u DISPLAY -u GTK_IM_MODULE -u QT_IM_MODULE -u XMODIFIERS \
  XDG_DATA_HOME="$work/data" XDG_CONFIG_HOME="$work/config" \
  timeout 60 dbus-run-session -- \
  kwin_wayland --virtual --socket "$socket" --width 1280 --height 800 \
    --no-lockscreen --no-global-shortcuts --no-kactivities \
    --exit-with-session "$work/scenario.sh" >"$work/kwin.log" 2>&1 || echo "kwin exit=$?"

echo "===== popup (app)"; grep -vE '_KEY ' "$work/popup.log" || true
echo "===== target (other app)"; grep -E 'FOCUS|BLUR|OPEN' "$work/target.log" || true
