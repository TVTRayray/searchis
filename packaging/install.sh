#!/usr/bin/env bash
# Install a built Searchis binary, its .desktop file (fake_input authorization) and icon.
#
# Usage: packaging/install.sh [--prefix DIR] [--bin FILE] [--data-home DIR] [--config-home DIR] [--autostart]
#   --prefix DIR       install root; the executable goes to DIR/bin/searchis (default /usr/local)
#   --bin FILE         executable to install (default target/release/searchis)
#   --data-home DIR    XDG data home for applications/ and icons/ (default $XDG_DATA_HOME or ~/.local/share)
#   --config-home DIR  XDG config home for --autostart (default $XDG_CONFIG_HOME or ~/.config)
#   --autostart        also install the XDG Autostart entry
# The .desktop Exec line is rewritten to the installed absolute path: KWin grants fake_input by
# matching that path, so the entry must name the exact file that runs.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
prefix=/usr/local bin="$root/target/release/searchis" autostart=0
data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
config_home="${XDG_CONFIG_HOME:-$HOME/.config}"
while (($#)); do
  case "$1" in
    --prefix) prefix="$2"; shift ;;
    --bin) bin="$2"; shift ;;
    --data-home) data_home="$2"; shift ;;
    --config-home) config_home="$2"; shift ;;
    --autostart) autostart=1 ;;
    -h | --help) sed -n '2,12p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done
[[ -x "$bin" ]] || { echo "executable not found: $bin (run cargo build --release first)" >&2; exit 2; }
[[ "$prefix" == /* ]] || prefix="$(realpath -m "$prefix")"
exe="$prefix/bin/searchis"

install -Dm755 "$bin" "$exe"
# '|' is the sed delimiter: reject paths that would break the substitution.
[[ "$exe" != *'|'* && "$exe" != *'&'* && "$exe" != *'\'* ]] || { echo "unsupported characters in $exe" >&2; exit 2; }
install -d "$data_home/applications" "$data_home/icons/hicolor/scalable/apps"
sed "s|^Exec=.*|Exec=$exe|" "$here/io.searchis.desktop" >"$data_home/applications/io.searchis.desktop"
install -m644 "$here/io.searchis.svg" "$data_home/icons/hicolor/scalable/apps/io.searchis.svg"
echo "installed $exe"
echo "installed $data_home/applications/io.searchis.desktop"
if ((autostart)); then
  install -d "$config_home/autostart"
  sed "s|^Exec=.*|Exec=$exe --background|" "$here/io.searchis.autostart.desktop" >"$config_home/autostart/io.searchis.desktop"
  echo "installed $config_home/autostart/io.searchis.desktop"
fi
echo "Log out and in (or restart KWin) if fake_input is still reported unavailable."
