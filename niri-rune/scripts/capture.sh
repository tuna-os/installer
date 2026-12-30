#!/bin/sh
# capture.sh BINARY DIR: a picture of each page in DIR, with the names and the content of the ones
# in frontends/niri/docs/screenshots. No display is needed. Those pictures were made where
# DejaVu Sans was the only font, so it is the font here.
set -eu
binary=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/../.."
export BOOTC_DEMO=1 LANG=C.UTF-8 TUNA_REDUCED_MOTION=1 \
    HOME=/home/user XDG_STATE_HOME= \
    BOOTC_INSTALLER_FONT="${BOOTC_INSTALLER_FONT-DejaVu Sans}" \
    BOOTC_INSTALLER_CODE_FONT="${BOOTC_INSTALLER_CODE_FONT-DejaVu Sans}" \
    BOOTC_INSTALLER_PRODUCT_NAME="${BOOTC_INSTALLER_PRODUCT_NAME:-Example OS}" \
    FISHERMAN_IMAGES_PATH="$PWD/shared/walkthrough/capture-catalog.json" \
    BOOTC_INSTALLER_FAKE_PROBE="$PWD/shared/probe/fixtures/laptop.json"
number=1
for page in welcome session source disk encryption account confirm progress done recovery tour \
    cancel-confirm cancelled offline rst wipe prerelease eula recovery-qr handoff qr failed; do
    file=$(printf '%02d-%s' "$number" "${page%-qr}")
    "$binary" --page "$page" --snap "$out/$file.png" --settle --size "${SIZE:-800x600}" \
        --scale "${SCALE:-1}"
    number=$((number + 1))
done
