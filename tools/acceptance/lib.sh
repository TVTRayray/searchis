# Helpers sourced by tools/acceptance/scenarios/*.sh inside the nested session.
# Each check appends one "PASS <name> - <detail>" / "FAIL <name> - <detail>" line to $RESULTS.

pass() { echo "PASS $1${2:+ - $2}" >>"$RESULTS"; }
fail() { echo "FAIL $1${2:+ - $2}" >>"$RESULTS"; }
# Observation that is neither PASS nor FAIL (platform fact that needs a human decision).
note() { echo "NOTE $1${2:+ - $2}" >>"$RESULTS"; }

# check <name> <detail> <command...>: PASS when the command succeeds.
check() {
  local name="$1" detail="$2"; shift 2
  if "$@"; then pass "$name" "$detail"; else fail "$name" "$detail"; fi
}

# wait_for <file> <extended-regex> [timeout-seconds=5]
wait_for() {
  local file="$1" pattern="$2" timeout="${3:-5}" i
  for ((i = 0; i < timeout * 20; i++)); do
    grep -Eq -- "$pattern" "$file" 2>/dev/null && return 0
    sleep 0.05
  done
  return 1
}

# wait_exit <pid> [timeout-seconds=5]: returns the process exit status, 124 on timeout.
wait_exit() {
  local pid="$1" timeout="${2:-5}" i
  for ((i = 0; i < timeout * 20; i++)); do
    if ! kill -0 "$pid" 2>/dev/null; then
      wait "$pid"
      return $?
    fi
    sleep 0.05
  done
  return 124
}

# Last line of <file> matching <regex>.
last_line() { grep -E -- "$2" "$1" 2>/dev/null | tail -1; }

# Session isolation: every client must talk to the nested compositor and the private bus only.
check_isolation() {
  local scope="$1"
  check "$scope/isolation-wayland" "WAYLAND_DISPLAY is the nested socket" \
    test "$WAYLAND_DISPLAY" = "$NESTED_SOCKET"
  check "$scope/isolation-runtime" "XDG_RUNTIME_DIR is private and has no other compositor socket" \
    bash -c '[[ "$XDG_RUNTIME_DIR" == "$WORK"/* ]] && [[ -S "$XDG_RUNTIME_DIR/$NESTED_SOCKET" ]] && [[ $(find "$XDG_RUNTIME_DIR" -maxdepth 1 -name "wayland-*" ! -name "$NESTED_SOCKET*" | wc -l) == 0 ]]'
  check "$scope/isolation-dbus" "private D-Bus session bus" \
    bash -c '[[ -n "$DBUS_SESSION_BUS_ADDRESS" && "$DBUS_SESSION_BUS_ADDRESS" != "$REAL_DBUS_ADDRESS" ]]'
  check "$scope/isolation-xdg" "private XDG_CONFIG_HOME / XDG_DATA_HOME" \
    bash -c '[[ "$XDG_CONFIG_HOME" == "$WORK"/* && "$XDG_DATA_HOME" == "$WORK"/* && -z "${DISPLAY:-}" ]]'
}

# Start a Qt input dialog as the paste/IME target; stdout receives the accepted text.
start_target() {
  QT_QPA_PLATFORM=wayland kdialog --title searchis-accept-target --inputbox "paste target" "" \
    >"$1" 2>"$1.err" &
  TARGET_PID=$!
}

# Quick search (G4): after typing a query of length <len>, wait until the <n>-th
# "quick-search-query len=<len>" line exists and a "quick-search-results" line follows it
# (results of superseded intermediate searches are dropped without a probe line).
# wait_query_results <log> <len> <n> [timeout-seconds=5]
wait_query_results() {
  local log="$1" len="$2" n="$3" timeout="${4:-5}" i ql rl
  for ((i = 0; i < timeout * 100; i++)); do
    ql=$(grep -nE -- "quick-search-query len=$len\$" "$log" 2>/dev/null | sed -n "${n}p" | cut -d: -f1)
    rl=$(grep -n -- 'quick-search-results ' "$log" 2>/dev/null | tail -1 | cut -d: -f1)
    [[ -n "$ql" && -n "$rl" ]] && ((rl > ql)) && return 0
    sleep 0.01
  done
  return 1
}
