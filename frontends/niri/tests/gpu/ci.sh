#!/usr/bin/env bash
# The whole GPU capture, inside a throwaway Fedora container that
# .github/workflows/screenshots-niri-gpu.yml starts with `podman run`: install
# the tools, build the mock fishermand and the backend, capture every page
# with run.sh, then audit the pixels. The checkout is mounted at the working
# directory, with tuna-os/fisherman in fishermand-src/.
# Run 52480827971 (2026-12-29, post-PR #714) verified the full flow on the GPU
# (/dev/dri/renderD128, AMD Radeon 8060S / radeonsi): 14 distinct 1280x800 captures
# from Welcome to Done with no hotkey overlay, no black/duplicate frames, clean
# logs, Unicode symbols (⬢, ⚠, ✓) rendering cleanly via the symbol fonts below,
# and an unclipped DListItem focus ring on Disk.
set -euo pipefail

cd "$(dirname "$0")/../../../.."
out=frontends/niri/docs/screenshots-gpu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

dnf -y install --setopt=install_weak_deps=False \
  niri weston grim wtype ImageMagick git golang mesa-dri-drivers \
  dejavu-sans-fonts dejavu-sans-mono-fonts \
  google-noto-sans-symbols-fonts google-noto-sans-symbols-2-fonts \
  at-spi2-core dbus-daemon dbus-tools python3 python3-pyatspi gobject-introspection \
  dnf-plugins-core
if ! dnf -y install quickshell; then
  dnf -y copr enable errornointernet/quickshell
  dnf -y install quickshell
fi
# Fail here, not after the captures, when atspi-dump.py cannot load.
python3 -I -c 'import pyatspi'

# -buildvcs=false: the mounted checkout may have a different owner, and git
# then refuses to give go the revision.
(cd fishermand-src/fisherman && CGO_ENABLED=0 go build -buildvcs=false -o "$work/fishermand" ./cmd/fishermand)
(cd frontends/niri/installer && go build -buildvcs=false -o tuna-installer-niri .)

# The session bus is for the AT-SPI check (atspi-dump.py).
dbus-run-session -- frontends/niri/tests/gpu/run.sh "$work/fishermand" "$out"

# Black frames and stalled duplicates are known failures, so fail the job on either.
shopt -s nullglob
files=("$out"/*.png)
if [ "${#files[@]}" -eq 0 ]; then
  echo "::error::no page was captured"
  exit 1
fi
bad=0
prev_hash=
for f in "${files[@]}"; do
  h=$(sha256sum <"$f")
  if [ "$h" = "$prev_hash" ]; then
    echo "::error::$f is identical to the previous capture"
    bad=1
  fi
  prev_hash=$h
  sd=$(magick "$f" -format '%[fx:standard_deviation]' info:)
  if awk -v s="$sd" 'BEGIN{exit !(s < 0.005)}'; then
    echo "::error::$f is uniform (stddev $sd)"
    bad=1
  fi
done
exit "$bad"
