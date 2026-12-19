#!/usr/bin/env bash
# Real niri + real Quickshell on a GPU render node, driven by key events, one
# grim capture per page. Run by .github/workflows/screenshots-niri-gpu.yml in
# a Fedora container with /dev/dri. Usage: run.sh <fishermand> <out-dir>
# Best effort: nobody has seen this run yet (it needs the runner group).
set -euo pipefail

fishermand=$1
out=$2
here=$(cd "$(dirname "$0")" && pwd)
niri_dir=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
pages=${PAGES:-24}

export XDG_RUNTIME_DIR=$work/run
mkdir -p "$XDG_RUNTIME_DIR" "$work/fsock" "$out"
chmod 700 "$XDG_RUNTIME_DIR"
pids=()
cleanup() { kill "${pids[@]}" 2>/dev/null || true; }
trap cleanup EXIT

# The mock daemon: the installer dials TUNA_FISHERMAN_SOCKET.
"$fishermand" --mock --scenario happy --socket-dir "$work/fsock" &
pids+=($!)
for _ in $(seq 1 100); do
  [ -S "$work/fsock/io.tunaos.Fisherman" ] && break
  sleep 0.1
done
test -S "$work/fsock/io.tunaos.Fisherman"

# niri has no headless backend, so it runs nested in a headless weston that
# uses the GPU render node.
weston --backend=headless --renderer=gl --socket=host-0 --width=1920 --height=1080 &
pids+=($!)
for _ in $(seq 1 100); do
  [ -S "$XDG_RUNTIME_DIR/host-0" ] && break
  sleep 0.1
done
test -S "$XDG_RUNTIME_DIR/host-0"

cat > "$work/niri.kdl" <<KDL
spawn-at-startup "quickshell" "-p" "$niri_dir/ui/installer.qml"
KDL
(
  export WAYLAND_DISPLAY=host-0
  exec niri -c "$work/niri.kdl"
) &
pids+=($!)
nested=
for _ in $(seq 1 200); do
  nested=$(cd "$XDG_RUNTIME_DIR" && ls -1 wayland-* 2>/dev/null | grep -v '\.lock$' | head -n1 || true)
  [ -n "$nested" ] && break
  sleep 0.2
done
test -n "$nested"
export WAYLAND_DISPLAY=$nested
export TUNA_BACKEND=$niri_dir/installer/tuna-installer-niri
export TUNA_FISHERMAN_SOCKET=$work/fsock/io.tunaos.Fisherman
export TUNA_INSTALLER_BACKEND=daemon

sleep 15 # let Quickshell open the window
for i in $(seq -w 1 "$pages"); do
  grim "$out/page-$i.png"
  wtype -k Return
  sleep 2
done
