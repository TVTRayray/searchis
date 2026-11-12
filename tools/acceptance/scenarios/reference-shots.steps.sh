# Sourced by scenarios/reference-shots.sh. Coordinates are relative to the 1100×760 Tauri manager
# window with the `searchis-accept-seed sample` data (6 items, sorted by update time).

# filter_select <query>: type into the list filter box and select the first result
# (list order follows update time, so rows are never addressed by position).
filter_select() {
  click "$main" 320 60
  xdotool key ctrl+a BackSpace
  xdotool type --delay 50 "$1"
  sleep 0.6
  click "$main" 340 217
}

# Manager, text snippet selected (重载 Nginx 配置, bash).
filter_select nginx-reload
shot manager-text-snippet "$main"

# Manager, file template selected (周报模板, md).
filter_select weekly-report
shot manager-file-template "$main"

# Settings view (left-sidebar bottom gear button).
click "$main" 151 733
shot settings "$main"
click "$main" 151 733

# Quick search window (empty query lists recent items).
"$TAURI_BIN" --toggle
search=$(window_id 'Searchis 快速检索') || { echo "quick search window not shown" >&2; exit 1; }
shot quick-search "$search"

# No typed-query shot: on Xvfb (no compositor) the transparent WebKit search window stops repainting
# after keyboard input and captures black; the empty-query state above is the baseline.
xdotool key Escape
