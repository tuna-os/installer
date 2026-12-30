#!/usr/bin/env bash
# Real niri + real Quickshell on a GPU render node, driven by key events, one
# grim capture per page. Run by frontends/niri/tests/gpu/ci.sh in a Fedora
# container with the render node. Usage: run.sh <fishermand> <out-dir>
# The output of each process goes to <out-dir>/*.log; a failure prints the
# tails. Run 52480827971 (2026-12-29, post-PR #714) of screenshots-niri-gpu.yml
# verified all 14 distinct 1280x800 captures from Welcome through Done on the
# GPU render node (/dev/dri/renderD128, AMD Radeon 8060S / radeonsi) with niri's
# hotkey overlay suppressed, clean symbol glyphs and unclipped focus ring, and
# clean logs. This script steps through the happy scenario page by
# page (picking a disk, filling the Account fields, waiting for the mock install
# to settle on Recovery key and acknowledging it, and choosing Not now on
# Handoff to reach Done) while tracking Quickshell's PID so it never captures a
# blank compositor frame after exit.
# Optional environment: PAGES (most captures, 24), MIN_PAGES (fewest distinct
# pages that count as a full run, 9), UI_WAIT (seconds for the window to open,
# 15), SETTLE (seconds to wait for a page transition, 5), INSTALL_WAIT (seconds
# to wait for the mock install to settle on Recovery key, 60), STEP_DELAY
# (mock fishermand --step-delay, 250ms), ATSPI_TIMEOUT (seconds for one AT-SPI
# dump, 20).
#
# It also reports what Quickshell exposes over AT-SPI (#753): one dump per
# capture in <out-dir>/atspi/, one of a second Quickshell started without
# QT_LINUX_ACCESSIBILITY_ALWAYS_ON, and <out-dir>/atspi-report.md. None of it
# fails the run. It needs a D-Bus session (ci.sh uses dbus-run-session).
set -euo pipefail

fishermand=$1
mkdir -p "$2"
out=$(cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
niri_dir=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
pages=${PAGES:-24}
min_pages=${MIN_PAGES:-9}
ui_wait=${UI_WAIT:-15}
settle=${SETTLE:-5}
install_wait=${INSTALL_WAIT:-60}
step_delay=${STEP_DELAY:-250ms}
atspi_timeout=${ATSPI_TIMEOUT:-20}
mkdir -p "$out/atspi"

export XDG_RUNTIME_DIR=$work/run
mkdir -p "$XDG_RUNTIME_DIR" "$work/fsock"
chmod 700 "$XDG_RUNTIME_DIR"
pids=()
cleanup() {
  local status=$? log
  if [ "$status" -ne 0 ]; then
    for log in "$out"/*.log; do
      [ -f "$log" ] || continue
      echo "== last lines of $(basename "$log") =="
      tail -n 60 "$log"
    done
  fi
  timeout -k 5 "$atspi_timeout" python3 -I "$here/atspi-dump.py" report "$out" ||
    echo "::warning::the AT-SPI report was not written"
  kill "${pids[@]}" 2>/dev/null || true
}
trap cleanup EXIT

# The mock daemon: the installer dials TUNA_FISHERMAN_SOCKET.
"$fishermand" --mock --scenario happy --socket-dir "$work/fsock" --step-delay "$step_delay" >"$out/fishermand.log" 2>&1 &
pids+=($!)
for _ in $(seq 1 100); do
  [ -S "$work/fsock/io.tunaos.Fisherman" ] && break
  kill -0 "${pids[0]}" 2>/dev/null || break # it died: do not wait for it
  sleep 0.1
done
test -S "$work/fsock/io.tunaos.Fisherman"

# niri has no headless backend, so it runs nested in a headless weston that
# uses the GPU render node.
weston --backend=headless --renderer=gl --socket=host-0 --width=1920 --height=1080 >"$out/weston.log" 2>&1 &
pids+=($!)
for _ in $(seq 1 100); do
  [ -S "$XDG_RUNTIME_DIR/host-0" ] && break
  sleep 0.1
done
test -S "$XDG_RUNTIME_DIR/host-0"

# The AT-SPI bus, before niri so that Quickshell finds it.
if [ -x /usr/libexec/at-spi-bus-launcher ] && [ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
  /usr/libexec/at-spi-bus-launcher --launch-immediately >"$out/atspi-bus.log" 2>&1 &
  pids+=($!)
  for _ in $(seq 1 50); do
    dbus-send --session --print-reply --dest=org.a11y.Bus /org/a11y/bus \
      org.a11y.Bus.GetAddress >/dev/null 2>&1 && break
    sleep 0.1
  done
fi

# atspi_dump <file-name> <quickshell-pid>. The placeholder stays when the dump
# hangs or crashes.
atspi_dump() {
  local file=$out/atspi/$1.json
  echo '{"status": "failed", "error": "the dump hung or crashed"}' >"$file"
  timeout -k 5 "$atspi_timeout" python3 -I "$here/atspi-dump.py" dump "$file" "$2" \
    >>"$out/atspi-dump.log" 2>&1 || true
}

dump_page() {
  atspi_dump "$(printf 'page-%02d' "$taken")" "$(cat "$work/quickshell.pid")"
}

export TUNA_BACKEND=$niri_dir/installer/tuna-installer-niri
export TUNA_FISHERMAN_SOCKET=$work/fsock/io.tunaos.Fisherman
export TUNA_INSTALLER_BACKEND=daemon

# niri may discard the output of what it spawns, so a wrapper keeps it and
# records Quickshell's PID (preserved across exec) for liveness checks.
cat > "$work/quickshell.sh" <<SH
#!/bin/sh
echo \$\$ > "$work/quickshell.pid"
export QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1
exec quickshell -p "$niri_dir/ui/installer.qml" >"$out/quickshell.log" 2>&1
SH
chmod +x "$work/quickshell.sh"
# Without a binding niri shows its "Important Hotkeys" overlay at start, and
# it covers the installer in every capture.
cat > "$work/niri.kdl" <<KDL
spawn-at-startup "$work/quickshell.sh"
hotkey-overlay {
    skip-at-startup
}
KDL
WAYLAND_DISPLAY=host-0 niri -c "$work/niri.kdl" >"$out/niri.log" 2>&1 &
pids+=($!)
nested=
for _ in $(seq 1 200); do
  for s in "$XDG_RUNTIME_DIR"/wayland-*; do
    if [ -S "$s" ]; then nested=$(basename "$s"); break; fi
  done
  [ -n "$nested" ] && break
  sleep 0.2
done
test -n "$nested"
export WAYLAND_DISPLAY=$nested

for _ in $(seq 1 100); do
  [ -f "$work/quickshell.pid" ] && break
  sleep 0.1
done
sleep "$ui_wait" # let Quickshell open the window

qs_alive() {
  local pid stat state
  [ -f "$work/quickshell.pid" ] || return 1
  pid=$(cat "$work/quickshell.pid" 2>/dev/null || true)
  [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null || return 1
  if [ -d /proc ]; then
    [ -r "/proc/$pid/stat" ] || return 1
    stat=$(cat "/proc/$pid/stat" 2>/dev/null || true)
    case "$stat" in
      *') '*) ;;
      *) return 1 ;;
    esac
    stat=${stat##*') '}
    state=${stat%% *}
    case "$state" in
      ''|Z|X|x) return 1 ;;
    esac
  fi
  return 0
}

# Capture only while Quickshell is alive; discard any frame captured as it
# exits so a blank compositor surface never lands in $out.
take_shot() {
  local dest=$1
  qs_alive || return 2
  grim "$dest"
  if ! qs_alive; then
    rm -f "$dest"
    return 2
  fi
  return 0
}

prev=
taken=0

# capture_new <label> [wait_seconds]
# Returns: 0 on new frame saved, 2 if Quickshell exited, 1 on stall/timeout.
capture_new() {
  local label=$1
  local max_wait=${2:-$settle}
  local tries=$((max_wait * 2))
  local shot cur rc i=0

  if [ "$taken" -ge "$pages" ]; then
    return 0
  fi
  shot=$(printf '%s/page-%02d.png' "$out" $((taken + 1)))

  while :; do
    rc=0
    take_shot "$shot" || rc=$?
    if [ "$rc" -ne 0 ]; then
      return "$rc"
    fi
    cur=$(sha256sum <"$shot")
    if [ "$cur" != "$prev" ]; then
      prev=$cur
      taken=$((taken + 1))
      dump_page
      return 0
    fi
    if [ "$i" -ge "$tries" ]; then
      rm -f "$shot"
      echo "::error::capture stalled on $label after $taken captures"
      return 1
    fi
    i=$((i + 1))
    sleep 0.5
  done
}

capture_step() {
  local label=$1
  local max_wait=${2:-$settle}
  local rc=0
  capture_new "$label" "$max_wait" || rc=$?
  if [ "$rc" -eq 2 ]; then
    echo "::error::quickshell exited before $label after $taken captures"
    return 1
  fi
  return "$rc"
}

# Wait for the active install progress screen to finish and settle on the next
# static page (Recovery key).
wait_settled_page() {
  local label=$1
  local max_wait=${2:-$install_wait}
  local probe=$work/probe.png
  local last='' stable=0 elapsed=0 cur shot rc

  if [ "$taken" -ge "$pages" ]; then
    return 0
  fi
  while :; do
    rc=0
    take_shot "$probe" || rc=$?
    if [ "$rc" -eq 2 ]; then
      echo "::error::quickshell exited while waiting for $label after $taken captures"
      return 1
    elif [ "$rc" -ne 0 ]; then
      return "$rc"
    fi
    cur=$(sha256sum <"$probe")
    if [ "$cur" != "$prev" ] && [ "$cur" = "$last" ]; then
      stable=$((stable + 1))
      if [ "$stable" -ge 2 ]; then
        shot=$(printf '%s/page-%02d.png' "$out" $((taken + 1)))
        mv "$probe" "$shot"
        prev=$cur
        taken=$((taken + 1))
        dump_page
        return 0
      fi
    else
      stable=0
      last=$cur
    fi
    if [ "$elapsed" -ge "$max_wait" ]; then
      rm -f "$probe"
      echo "::error::$label did not settle within ${max_wait}s after $taken captures"
      return 1
    fi
    elapsed=$((elapsed + 1))
    sleep 1
  done
}

# 1. Welcome -> Session
capture_step "welcome"
wtype -k Return
sleep 1

# 2. Session -> Source (ConfigureTarget runs on the daemon path)
capture_step "session" "$((settle + 5))"
wtype -k Return
sleep 1

# 3. Source -> Disk
capture_step "source" "$((settle + 5))"
wtype -k Return
sleep 1

# 4. Disk: Tab focuses the first enabled disk row, Space selects it.
capture_step "disk"
wtype -k Tab
wtype -k space
sleep 1
capture_step "disk-selected"
wtype -k Return
sleep 1

# 5. Encryption (happy has TPM, so tpm2-luks is preselected) -> Account
capture_step "encryption"
wtype -k Return
sleep 1

# 6. Account: fill Username, Full name, Password, Password again, then Tab past
# Show passwords and Back onto Continue so focus leaves DTextField and Return
# is enabled.
capture_step "account"
wtype -k Tab
wtype "tuna"
wtype -k Tab
wtype "Tuna"
wtype -k Tab
wtype "tunapass1"
wtype -k Tab
wtype "tunapass1"
wtype -k Tab
wtype -k Tab
wtype -k Tab
sleep 1
capture_step "account-filled"
wtype -k Return
sleep 1

# 7. Confirm -> Installing
capture_step "confirm" "$((settle + 5))"
wtype -k Return
sleep 0.3

# 8. Installing -> settle onto Recovery key
capture_step "installing"
wait_settled_page "recovery" "$install_wait"

# 9. Recovery key: Tab past Copy to clipboard onto recoveryAckButton, Space
# toggles acknowledgement, then Return advances to Handoff.
wtype -k Tab
wtype -k Tab
wtype -k space
sleep 1
capture_step "recovery-ack"
wtype -k Return
sleep 1

# 10. Handoff: happy uses reboot mode (Tab 1 is Restart, Tab 2 is Not now).
# Click Not now to reach Done; if Quickshell exits (e.g. migrate mode), stop
# cleanly without capturing a blank frame.
capture_step "handoff" "$((settle + 5))"
wtype -k Tab
wtype -k Tab
wtype -k space
sleep 1

# 11. Done (terminal page: do not click Close, Power off, or Restart).
rc=0
capture_new "done" || rc=$?
if [ "$rc" -eq 1 ]; then
  exit 1
fi

if [ "$taken" -lt "$min_pages" ]; then
  echo "::error::only $taken distinct pages were captured, expected at least $min_pages"
  exit 1
fi

# 12. Is the variable needed? After the captures, so they are not disturbed:
# a second Quickshell without it, dumped on its first page. An empty tree means
# nothing unless that window is on screen, so compare with the frame without it.
kill "$(cat "$work/quickshell.pid")" 2>/dev/null || true
for _ in $(seq 1 100); do
  qs_alive || break
  sleep 0.1
done
sleep 1 # let niri finish closing the window
grim "$work/blank.png" || true
env -u QT_LINUX_ACCESSIBILITY_ALWAYS_ON \
  quickshell -p "$niri_dir/ui/installer.qml" >"$out/quickshell-no-env.log" 2>&1 &
no_env=$!
pids+=("$no_env")
sleep "$ui_wait"
shown=
for _ in $(seq 1 100); do
  if [ -f "$work/blank.png" ] && grim "$work/no-env.png" &&
    [ "$(sha256sum <"$work/blank.png")" != "$(sha256sum <"$work/no-env.png")" ]; then
    shown=yes
    break
  fi
  sleep 0.1
done
if [ -n "$shown" ]; then
  atspi_dump no-env-page-01 "$no_env"
else
  echo '{"status": "failed", "error": "the second Quickshell showed no window"}' \
    >"$out/atspi/no-env-page-01.json"
fi
