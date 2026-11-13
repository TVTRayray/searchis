#!/usr/bin/env bash
# G7 packaging: install with packaging/install.sh into a temp prefix (private XDG dirs), then check the
# installed .desktop / autostart entries and fake_input capability of an executable started from the
# installed path. The installed `searchis` is the real release binary; fake_input capability is measured with
# the acceptance probe copied to the same installed-path layout (the app itself has no capability CLI).
set -u
source "$ACCEPT_DIR/lib.sh"
cd "$WORK"
check_isolation packaging
export SEARCHIS_ACCEPTANCE_PROBE=1
root="$(cd "$ACCEPT_DIR/../.." && pwd)"

prefix="$WORK/prefix" probe_prefix="$WORK/probe-prefix"
"$root/packaging/install.sh" --prefix "$prefix" --bin "$APP_BIN" \
  --data-home "$XDG_DATA_HOME" --config-home "$XDG_CONFIG_HOME" --autostart >install.log 2>&1
check packaging/install-ok "install.sh succeeded" test $? -eq 0
desktop="$XDG_DATA_HOME/applications/io.searchis.desktop"
check packaging/exe-installed "executable installed at the prefix" test -x "$prefix/bin/searchis"
check packaging/desktop-exec "Exec names the installed absolute path" grep -qxF "Exec=$prefix/bin/searchis" "$desktop"
check packaging/desktop-fake-input "X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input declared" \
  grep -qxF 'X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input' "$desktop"
check packaging/desktop-icon "icon installed" test -f "$XDG_DATA_HOME/icons/hicolor/scalable/apps/io.searchis.svg"
check packaging/autostart-entry "autostart entry with --background and fake_input" \
  bash -c "grep -qxF 'Exec=$prefix/bin/searchis --background' '$XDG_CONFIG_HOME/autostart/io.searchis.desktop' && grep -qxF 'X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input' '$XDG_CONFIG_HOME/autostart/io.searchis.desktop'"
check packaging/desktop-validates "desktop-file-validate (skipped when absent)" \
  bash -c "! command -v desktop-file-validate >/dev/null || desktop-file-validate '$desktop'"

# fake_input from an executable at the installed path (grant file comes from install.sh, not from run.sh).
"$root/packaging/install.sh" --prefix "$probe_prefix" --bin "$BIN/searchis-accept-probe" \
  --data-home "$XDG_DATA_HOME" --config-home "$XDG_CONFIG_HOME" >probe-install.log 2>&1
check packaging/probe-install-ok "stand-in installed" test $? -eq 0
# The second install replaced the entry's Exec; both installed paths are checked against their own desktop copy.
"$probe_prefix/bin/searchis" caps >caps.log 2>&1
check packaging/fake-input "fake_input available to the executable started from the installed path" \
  grep -qF '"fakeInput":true' caps.log

# The installed release binary starts, finishes platform start-up and quits via IPC.
"$prefix/bin/searchis" --background >app.log 2>app.err &
APP_PID=$!
check packaging/app-starts "installed searchis completed platform start-up" wait_for app.log '^PROBE [0-9]+ platform-started' 15
"$prefix/bin/searchis" --quit >quit.log 2>&1
wait_exit "$APP_PID" 10
check packaging/app-quits "installed searchis exited after --quit" test $? -eq 0
