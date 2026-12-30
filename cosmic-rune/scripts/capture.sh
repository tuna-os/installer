#!/bin/sh
# capture.sh BINARY DIR: a picture of each page in DIR, filled as frontends/cosmic/src/capture.rs
# fills the ones of the current frontend. No display is needed.
set -eu
binary=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
# The logo of the branding is an icon of a theme, as on a live medium.
mkdir -p "$work/icons/hicolor"
cp -r data/icons/hicolor/scalable "$work/icons/hicolor/"
export LANG=C.UTF-8 LC_ALL=C.UTF-8 \
    XDG_DATA_DIRS="$work:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}" \
    BOOTC_INSTALLER_BRANDING="$PWD/shared/walkthrough/capture-branding.json" \
    BOOTC_INSTALLER_PRODUCT_NAME="${BOOTC_INSTALLER_PRODUCT_NAME:-Example OS}" \
    FISHERMAN_IMAGES_PATH="$PWD/shared/walkthrough/capture-catalog.json" \
    BOOTC_INSTALLER_FAKE_PROBE="$PWD/shared/probe/fixtures/laptop.json"
n=0
for page in requirements try-or-install image language keyboard timezone network prerelease eula rst \
    disk wipe-or-free encryption options account tour confirm installing recovery-key handoff done \
    cancel cancelled offline failed recovery-key-failed handoff-failed; do
    n=$((n + 1))
    "$binary" --page "$page" --snap "$out/$(printf %02d $n)-$page.png" --settle \
        --size "${SIZE:-1000x700}" --scale "${SCALE:-1}"
done
