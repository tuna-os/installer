#!/usr/bin/env bash
# Real niri + real Quickshell on a GPU render node, driven by key events, one
# grim capture per page. Run by frontends/niri/tests/gpu/ci.sh in a Fedora
# container with the render node. Usage: run.sh <fishermand> <out-dir>
# The output of each process goes to <out-dir>/*.log; a failure prints the
# tails. Run 52352935390 of screenshots-niri-gpu.yml showed that weston and niri
# render on the GPU render node and that Quickshell loads against the mock
# daemon; the capture then stalled on the Disk page, where Enter does nothing
# until a disk is picked. The loop below picks one and stops at the end of the
# flow instead of repeating the last page.
# Optional environment: PAGES (most captures, 24), MIN_PAGES (fewest distinct
# pages that count as a full run, 9), UI_WAIT (seconds for the window to open,
# 15), SETTLE (seconds to wait for a slow page before nudging it, 5).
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
  kill "${pids[@]}" 2>/dev/null || true
}
trap cleanup EXIT

# The mock daemon: the installer dials TUNA_FISHERMAN_SOCKET.
"$fishermand" --mock --scenario happy --socket-dir "$work/fsock" >"$out/fishermand.log" 2>&1 &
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

export TUNA_BACKEND=$niri_dir/installer/tuna-installer-niri
export TUNA_FISHERMAN_SOCKET=$work/fsock/io.tunaos.Fisherman
export TUNA_INSTALLER_BACKEND=daemon

# niri may discard the output of what it spawns, so a wrapper keeps it.
cat > "$work/quickshell.sh" <<SH
#!/bin/sh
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

sleep "$ui_wait" # let Quickshell open the window
prev=
taken=0
for i in $(seq -w 1 "$pages"); do
  shot=$out/page-$i.png
  grim "$shot"
  cur=$(sha256sum <"$shot")
  if [ "$cur" = "$prev" ]; then
    # Enter did not leave the page. A slow page may still be changing.
    sleep "$settle"
    grim "$shot"
    cur=$(sha256sum <"$shot")
  fi
  if [ "$cur" = "$prev" ]; then
    # Some pages need a choice first (Enter does nothing on the Disk page
    # until a disk is picked): Tab to the first control and Space to pick it.
    wtype -k Tab
    wtype -k space
    sleep 1
    grim "$shot"
    cur=$(sha256sum <"$shot")
  fi
  if [ "$cur" = "$prev" ]; then
    rm -f "$shot"
    echo "no new page after $taken captures: the flow ended or is stuck"
    break
  fi
  prev=$cur
  taken=$((taken + 1))
  wtype -k Return
  sleep 2
done
if [ "$taken" -lt "$min_pages" ]; then
  echo "::error::only $taken distinct pages were captured, expected at least $min_pages"
  exit 1
fi
