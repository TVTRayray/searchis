#!/usr/bin/env bash
# Build the release executable and assemble dist/searchis-<version>/ :
#   searchis                      stripped executable
#   SHA256SUMS                    SHA-256 of every file in the directory
#   DEPENDENCIES.txt              runtime requirements (shared libraries with owning packages, tools)
#   RUN.txt                       how to start and authorize it
#   io.searchis.desktop, io.searchis.autostart.desktop, io.searchis.svg, install.sh
# No PKGBUILD, installer or auto-update is produced (PRD A-10).
# Usage: packaging/release.sh [--no-build] [--out DIR]
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
build=1 out_base="$root/dist"
while (($#)); do
  case "$1" in
    --no-build) build=0 ;;
    --out) out_base="$(realpath -m "$2")"; shift ;;
    -h | --help) sed -n '2,12p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/crates/searchis-app/Cargo.toml" | head -1)"
((build)) && (cd "$root" && cargo build --release -p searchis-app)
src="$root/target/release/searchis"
[[ -x "$src" ]] || { echo "missing $src" >&2; exit 2; }

dir="$out_base/searchis-$version"
rm -rf "$dir"
mkdir -p "$dir"
install -m755 "$src" "$dir/searchis"
strip --strip-unneeded "$dir/searchis"
install -m644 "$here/io.searchis.desktop" "$here/io.searchis.autostart.desktop" "$here/io.searchis.svg" "$dir/"
install -m755 "$here/install.sh" "$dir/install.sh"

{
  echo "# Searchis $version runtime dependencies (Arch Linux, KDE Plasma 6 Wayland)"
  echo
  echo "## Shared libraries (ldd) and owning packages"
  ldd "$dir/searchis" | awk '/=> \//{print $3}' | sort -u | while read -r lib; do
    pkg="$(pacman -Qoq "$lib" 2>/dev/null | head -1 || true)"
    echo "${pkg:-unknown}  $lib"
  done
  echo
  echo "## Session components"
  echo "kwin (Plasma 6 Wayland session: wlr-layer-shell, ext_data_control_v1, org_kde_kwin_fake_input)"
  echo "plasma-workspace (KGlobalAccel and StatusNotifierItem host, for Alt+O and the tray)"
  echo
  echo "## Optional tools (features degrade gracefully when missing)"
  echo "xdg-utils (xdg-open: open template files and folders)"
  echo "xdg-desktop-portal + xdg-desktop-portal-kde (file/folder choosers for import, export and backup)"
  echo "fcitx5 (input method; composition is supported)"
} >"$dir/DEPENDENCIES.txt"

cat >"$dir/RUN.txt" <<R
Searchis $version

Start:        ./searchis            (resident process; opens the manager window)
Background:   ./searchis --background
Commands to a running instance: --toggle, --show-search, --show-manager, --settings, --about, --quit
              (see ./searchis --help)

Authorize automatic paste (KWin fake_input): the executable must be started from the path named in
the .desktop file's Exec line. Install with

  ./install.sh --prefix ~/.local            # binary ~/.local/bin/searchis + ~/.local/share/applications/io.searchis.desktop
  ./install.sh --prefix ~/.local --autostart

then start ~/.local/bin/searchis (log out and in if automatic paste is reported unavailable).
Without authorization Searchis copies only and never reports a successful paste.
Default global shortcut: Alt+O (change it in Settings). Data: \$XDG_DATA_HOME/io.searchis.desktop.
Verify the download: sha256sum -c SHA256SUMS
R

(cd "$dir" && sha256sum -- * >SHA256SUMS)
echo "release directory: $dir"
cat "$dir/SHA256SUMS"
