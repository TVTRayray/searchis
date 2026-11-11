#!/usr/bin/env bash
# IME scenario inside a private D-Bus + headless nested KWin with fcitx5 as the
# Wayland input method. fcitx5 config and Rime data are COPIED (timestamps kept)
# into a temp dir, so the user's real IME state is never read-write shared.
#
# Phase A (control): type pinyin into the normal xdg-toplevel target window.
# Phase B (popup):   1. "nihao" + Space commits 你好 in the layer-shell popup
#                    2. Enter while composing commits raw preedit, must NOT submit
#                    3. Enter after commit submits -> clipboard -> Ctrl+V into target
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bin="$here/target/debug/searchis-gpui-spike"
[[ -x "$bin" ]] || { echo "build first"; exit 2; }

work="$(mktemp -d -t searchis-spike-ime.XXXXXX)"
mkdir -p "$work/data/applications" "$work/config" "$work/data/fcitx5"
cp -a "$HOME/.config/fcitx5" "$work/config/fcitx5"
cp -a "$HOME/.local/share/fcitx5/rime" "$work/data/fcitx5/rime"
cat >"$work/data/applications/searchis-spike.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Searchis Spike
Exec=$bin
NoDisplay=true
X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input
EOF
cat >"$work/fcitx5-verbose.sh" <<EOF
#!/usr/bin/env bash
exec /usr/bin/fcitx5 --verbose='default=5,wayland=5,rime=5,inputcontext=5,key_trace=5' "\$@" 2>"$work/fcitx5.log"
EOF
chmod +x "$work/fcitx5-verbose.sh"

socket="searchis-spike-ime-$$"
cat >"$work/scenario.sh" <<EOF
#!/usr/bin/env bash
set -u
export WAYLAND_DISPLAY=$socket
unset DISPLAY
cd "$work"
mkfifo keys.fifo
"$bin" driver <keys.fifo >inject.log 2>&1 & driver=\$!
exec 9>keys.fifo
k() { echo "\$1" >&9; sleep "\$2"; }
sleep 13  # let fcitx5 + Rime start (IM protocol ready ~10s in nested KWin)
SPIKE_TARGET_NO_FOCUS=${SPIKE_TARGET_NO_FOCUS:-} "$bin" target >target.log 2>target.err & target=\$!
sleep 2.5
echo "--- phase A (target toplevel)" >>inject.log
k "type nihao"  0.5
k "space"       0.8
SPIKE_REFOCUS_MS=${SPIKE_REFOCUS_MS:-} SPIKE_POPUP_KIND=${SPIKE_POPUP_KIND:-overlay-exclusive} WAYLAND_DEBUG=${SPIKE_WLDEBUG:-0} "$bin" popup --cycles 1 >popup.log 2>popup.err & popup=\$!
sleep 2.5
echo "--- phase B (layer-shell popup)" >>inject.log
k "type nihao"  0.5   # 1. compose
k "space"       0.6   #    select first candidate -> 你好
k "type shijie" 0.5   # 2. compose again
k "enter"       0.8   #    Enter while composing: must commit raw text, not submit
k "enter"       0.6   # 3. real submit -> clipboard -> Ctrl+V into target
{ timeout 2 wl-paste --list-types; echo "text: \$(timeout 2 wl-paste -t text/plain)"; } >>clipboard.log 2>&1
wait \$popup || true
sleep 0.5
exec 9>&-
kill \$target \$driver 2>/dev/null || true
EOF
chmod +x "$work/scenario.sh"

echo "spike-ime: work dir $work"
env -u WAYLAND_DISPLAY -u DISPLAY -u GTK_IM_MODULE -u QT_IM_MODULE -u XMODIFIERS \
  XDG_DATA_HOME="$work/data" XDG_CONFIG_HOME="$work/config" \
  timeout 120 dbus-run-session -- \
  kwin_wayland --virtual --socket "$socket" --width 1280 --height 800 \
    --no-lockscreen --no-global-shortcuts --no-kactivities \
    --inputmethod "$work/fcitx5-verbose.sh" \
    --exit-with-session "$work/scenario.sh" >"$work/kwin.log" 2>&1 || echo "kwin exit=$?"

for f in popup target inject clipboard; do
  echo "===== $f"; grep -vE '_KEY ' "$work/$f.log" 2>/dev/null || true
done
