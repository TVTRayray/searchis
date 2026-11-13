#!/usr/bin/env bash
# Searchis system-integration acceptance (G2 wayland-platform; constitution §5).
#
# Every scenario runs inside a private D-Bus session (dbus-run-session) and a headless
# nested KWin (kwin_wayland --virtual) with its own Wayland socket, XDG_RUNTIME_DIR,
# XDG_CONFIG_HOME and XDG_DATA_HOME. Nothing connects to the real desktop session:
# WAYLAND_DISPLAY/DISPLAY/IM variables are removed before KWin starts, and the real
# compositor socket is not reachable from the private runtime dir.
# fake_input is granted through temporary .desktop files (X-KDE-Wayland-Interfaces) in
# the private XDG_DATA_HOME. With --ime the user's fcitx5 config and Rime data are
# COPIED (cp -a) into the temp dir; the originals are only read.
#
# Usage: tools/acceptance/run.sh [--ime] [--no-build] [--keep-tmp] [--debug-app]
#                                [--only main|ime|kglobalaccel|app|quick|manager|editing|settings|settingskga|onboarding|packaging|mperf|mshots|eshots|sshots|perf|shots]
# The app session (G3 app-shell), the quick session (G4 quick-search) and the perf session
# (NFR-PERF-01/06, 100 samples each) run the real `searchis` binary, release build by default
# (latency targets are defined for release); --debug-app uses the debug build instead.
# The private work dir (mktemp searchis-accept.*) is removed on exit, also after failures and Ctrl-C/TERM;
# --keep-tmp (alias --keep) leaves it in place for inspection. A session whose kwin dies from a signal or that
# records no PASS/FAIL result counts as FAIL.
# --ime additionally drives the real app's quick search with fcitx5/Rime composition.
# Exit status: 0 when no check failed (NOTE lines are platform observations), 1 otherwise,
# 2 on missing prerequisites.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
with_ime=0 build=1 keep=0 only="" app_profile=release
while (($#)); do
  case "$1" in
    --ime) with_ime=1 ;;
    --no-build) build=0 ;;
    --keep | --keep-tmp) keep=1 ;;
    --debug-app) app_profile=debug ;;
    --only) only="$2"; shift ;;
    -h | --help) sed -n '2,25p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

for tool in kwin_wayland dbus-run-session wl-paste wl-copy kdialog busctl cargo; do
  command -v "$tool" >/dev/null || { echo "missing prerequisite: $tool" >&2; exit 2; }
done
if ((with_ime)); then
  command -v fcitx5 >/dev/null || { echo "missing prerequisite: fcitx5" >&2; exit 2; }
fi

want() { [[ -z "$only" || "$only" == "$1" ]]; }
needs_app() { want app || want quick || want manager || want editing || want settings || [[ "$only" == settingskga ]] || want onboarding || want packaging || want perf || [[ "$only" == mperf || "$only" == mshots || "$only" == eshots || "$only" == sshots ]] || [[ "$only" == shots ]] || { want ime && ((with_ime)); }; }
if ((build)); then
  (cd "$root" && cargo build -q -p searchis-acceptance)
  if needs_app; then
    if [[ "$app_profile" == release ]]; then
      (cd "$root" && cargo build -q --release -p searchis-app)
    else
      (cd "$root" && cargo build -q -p searchis-app)
    fi
  fi
fi
bin="$root/target/debug"
app_bin="$root/target/$app_profile/searchis"
for b in searchis-accept-driver searchis-accept-probe searchis-accept-seed searchis-accept-portal; do
  [[ -x "$bin/$b" ]] || { echo "missing $bin/$b (run without --no-build)" >&2; exit 2; }
done
if needs_app && [[ ! -x "$app_bin" ]]; then
  echo "missing $app_bin (run without --no-build)" >&2; exit 2
fi

work="$(mktemp -d -t searchis-accept.XXXXXX)"
results="$work/results.txt"
: >"$results"
if ((!keep)); then
  trap 'rm -rf "$work"' EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM
fi
echo "acceptance: work dir $work"

# Listing (path, size, mtime) of the user's IME data: the nested session must not change it.
# `|| true`: the real session's fcitx5 may delete a temp file mid-walk (find exits 1), which must not
# abort the whole run under `set -e` (G3 review finding); the comparison below still reports changes.
ime_listing() {
  { find "$HOME/.config/fcitx5" "$HOME/.local/share/fcitx5/rime" -printf '%p %s %T@\n' 2>/dev/null || true; } | sort
}
ime_listing >"$work/ime-before.txt"

# run_session <name> <scenario> [extra kwin args...]; SESSION_TIMEOUT overrides the 180 s limit.
run_session() {
  local name="$1" scenario="$2" limit="${SESSION_TIMEOUT:-180}"; shift 2
  local before_lines
  before_lines=$(grep -cE '^(PASS|FAIL)' "$results" || true)
  local dir="$work/$name" socket="searchis-accept-$name-$$" start end status=0
  mkdir -p "$dir/config" "$dir/data/applications" "$dir/runtime"
  chmod 700 "$dir/runtime"
  # Temporary fake_input grants for the probe (the app under test) and the test keyboard.
  local exe
  for exe in searchis-accept-probe searchis-accept-driver searchis; do
    local exe_path="$bin/$exe"
    [[ "$exe" == searchis ]] && exe_path="$app_bin"
    cat >"$dir/data/applications/$exe.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=$exe
Exec=$exe_path
NoDisplay=true
X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input
EOF
  done
  local kwin_args=(--virtual --socket "$socket" --width 1280 --height 800
    --no-lockscreen --no-kactivities "$@")
  if [[ "$name" == ime ]]; then
    mkdir -p "$dir/data/fcitx5"
    cp -a "$HOME/.config/fcitx5" "$dir/config/fcitx5"
    cp -a "$HOME/.local/share/fcitx5/rime" "$dir/data/fcitx5/rime"
    kwin_args+=(--inputmethod /usr/bin/fcitx5)
  fi
  start=$(date +%s%N)
  env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DISPLAY -u GTK_IM_MODULE -u QT_IM_MODULE \
    -u XMODIFIERS -u SESSION_MANAGER -u QT_QPA_PLATFORM -u DBUS_SESSION_BUS_ADDRESS \
    XDG_CONFIG_HOME="$dir/config" XDG_DATA_HOME="$dir/data" XDG_RUNTIME_DIR="$dir/runtime" \
    XDG_SESSION_TYPE=wayland \
    WORK="$dir" BIN="$bin" APP_BIN="$app_bin" ACCEPT_DIR="$here" RESULTS="$results" NESTED_SOCKET="$socket" \
    REAL_DBUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-}" SHOTS_DIR="${SHOTS_DIR:-}" \
    timeout "$limit" dbus-run-session -- \
    kwin_wayland "${kwin_args[@]}" --exit-with-session "$here/scenarios/$scenario" \
    >"$dir/kwin.log" 2>&1 || status=$?
  end=$(date +%s%N)
  echo "session $name: $(((end - start) / 1000000)) ms (kwin exit $status)" | tee -a "$work/timing.txt"
  if ((status == 124)); then
    echo "FAIL $name/timeout - nested session exceeded $limit s" >>"$results"
  elif ((status >= 128)); then
    echo "FAIL $name/kwin-crashed - nested kwin_wayland ended by signal (exit $status), see $dir/kwin.log" >>"$results"
  elif (($(grep -cE '^(PASS|FAIL)' "$results" || true) == before_lines)); then
    echo "FAIL $name/no-results - session recorded no PASS/FAIL result (kwin exit $status), see $dir/kwin.log" >>"$results"
  fi
}

total_start=$(date +%s%N)
want main && run_session main main.sh --no-global-shortcuts
if want ime; then
  if ((with_ime)); then
    run_session ime ime.sh --no-global-shortcuts
  else
    echo "SKIP ime - pass --ime to run the fcitx5/Rime warm-up scenario" >>"$results"
  fi
fi
# KGlobalAccel lives inside KWin: this session keeps global shortcuts enabled
# (still private D-Bus + private XDG_CONFIG_HOME, so the user's shortcuts are untouched).
want kglobalaccel && run_session kglobalaccel kglobalaccel.sh
# G3 app-shell: the real searchis binary (no global shortcuts; tray watcher absent on purpose).
want app && run_session app app-shell.sh --no-global-shortcuts
# G4 quick-search: key semantics, paste flow, formatted copy, export, AC-03/04/35.
want quick && run_session quick quick-search.sh --no-global-shortcuts
# NFR-PERF-01 / NFR-PERF-06 in release: 100 toggles, 100 md and 100 xlsx formatted copies.
want perf && SESSION_TIMEOUT=420 run_session perf quick-perf.sh --no-global-shortcuts
# G5a manager-window: left bar views, search, keyboard, trash lifecycle, privacy of probes and logs.
want manager && run_session manager manager.sh --no-global-shortcuts
# G5b snippet-editing: text form + code editor (byte fidelity, language highlight, sensitive lazy load, revision
# conflict, unsaved-leave confirmation), file template detail (open / open-with / export / formatted copy with
# stand-ins), import via the stand-in FileChooser portal and drag-and-drop, group / blank-template dialogs.
want editing && SESSION_TIMEOUT=300 run_session editing snippet-editing.sh --no-global-shortcuts
# G6 settings-onboarding: settings view (every setting, shortcut dialog, zip export / import / reset, AC-36 round trip)
# and the 6-step first-run wizard (environment check with measured values, resume after a crash, finish / skip).
want settings && SESSION_TIMEOUT=300 run_session settings settings.sh --no-global-shortcuts
# Same view against real KGlobalAccel in the nested KWin (shortcut change, conflict keeps the old one, key delivery).
want settingskga && run_session settingskga settings-shortcut.sh
want onboarding && SESSION_TIMEOUT=240 run_session onboarding onboarding.sh --no-global-shortcuts
# G7 packaging: packaging/install.sh into a temp prefix, installed .desktop grant, fake_input from the installed path.
want packaging && run_session packaging packaging.sh --no-global-shortcuts
# NFR-PERF-02 for the manager list (10,000 snippets, 100 groups) in release; only with --only mperf.
[[ "$only" == mperf ]] && SESSION_TIMEOUT=300 run_session mperf manager-perf.sh --no-global-shortcuts
# Evidence screenshots of the manager window (only with --only mshots; SHOTS_DIR selects the output directory).
[[ "$only" == mshots ]] && run_session mshots manager-shots.sh --no-global-shortcuts
# G5b evidence screenshots (text form, sensitive, file template, dialogs; light and dark); only with --only eshots.
[[ "$only" == eshots ]] && run_session eshots snippet-editing-shots.sh --no-global-shortcuts
# G6 evidence screenshots (settings sections, shortcut dialog, wizard steps; light and dark); only with --only sshots.
[[ "$only" == sshots ]] && SESSION_TIMEOUT=240 run_session sshots settings-shots.sh --no-global-shortcuts
# Evidence screenshots (only with --only shots; SHOTS_DIR selects the output directory).
[[ "$only" == shots ]] && run_session shots quick-shots.sh --no-global-shortcuts

ime_listing >"$work/ime-after.txt"
if cmp -s "$work/ime-before.txt" "$work/ime-after.txt"; then
  echo "PASS host/ime-data-untouched - user fcitx5/Rime files unchanged" >>"$results"
else
  # The real session's own fcitx5 may update its Rime user dictionary while the user types;
  # list the changed paths so the cause can be attributed.
  # diff exits 1 when the listings differ: keep `set -e -o pipefail` from aborting before the summary.
  changed=$({ diff "$work/ime-before.txt" "$work/ime-after.txt" || true; } | grep -E '^[<>]' | awk '{print $2}' | sort -u | tr '\n' ' ')
  echo "FAIL host/ime-data-untouched - user fcitx5/Rime files changed during the run: $changed" >>"$results"
fi
total_end=$(date +%s%N)

echo "===== results"
cat "$results"
pass_count=$(grep -c '^PASS' "$results" || true)
fail_count=$(grep -c '^FAIL' "$results" || true)
note_count=$(grep -c '^NOTE' "$results" || true)
echo "===== summary: $pass_count passed, $fail_count failed, $note_count notes, total $(((total_end - total_start) / 1000000)) ms"
if ((fail_count > 0)); then
  ((keep)) || echo "work dir removed on exit; rerun with --keep-tmp to inspect it"
  exit 1
fi
