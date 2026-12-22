#!/usr/bin/env bash
# Real niri + real Quickshell on a GPU render node, driven by key events, one
# grim capture per page. Run by frontends/niri/tests/gpu/ci.sh in a Fedora
# container with the render node. Usage: run.sh <fishermand> <out-dir>
# The output of each process goes to <out-dir>/*.log; a failure prints the
# tails. Best effort: the capture has not yet run on the GPU.
set -euo pipefail

fishermand=$1
mkdir -p "$2"
out=$(cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
niri_dir=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
pages=${PAGES:-24}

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
cat > "$work/niri.kdl" <<KDL
spawn-at-startup "$work/quickshell.sh"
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

sleep 15 # let Quickshell open the window
for i in $(seq -w 1 "$pages"); do
  grim "$out/page-$i.png"
  wtype -k Return
  sleep 2
done
