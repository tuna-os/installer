#!/bin/sh
# capture.sh BINARY DIR: a picture of each page in DIR, filled as frontends/kde/tests/capture.cpp
# fills the ones of the Qt frontend. No display is needed.
#
# compare_images.py of rune-adwaita compares two folders of pictures. For it, DIR/ours is filled,
# DIR/real links to the committed pictures of the Qt frontend, and DIR/pages names them all.
set -eu
binary=$(realpath "$1")
mkdir -p "$2/ours" "$2/real"
out=$(realpath "$2")
cd "$(dirname "$0")/../.."
qt=$PWD/frontends/kde
# BREEZE is a folder with icons/breeze, when the one of the system is of an older version.
export XDG_DATA_DIRS="${BREEZE:+$BREEZE:}${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export LANG=C.UTF-8 BOOTC_INSTALLER_BACKEND=legacy BOOTC_INSTALLER_PRODUCT_NAME=TunaOS \
    BOOTC_INSTALLER_BRANDING="$PWD/shared/walkthrough/capture-branding.json" \
    BOOTC_INSTALLER_ICON_DIR="$PWD/data/icons/hicolor/scalable/apps" \
    BOOTC_INSTALLER_FAKE_PROBE="$PWD/shared/probe/fixtures/laptop.json" \
    TUNA_OS_RELEASE_FILE="$qt/tests/testdata/os-release-experiment" \
    TUNA_EULA_FILE="$qt/tests/testdata/eula-agreement.xml"
for picture in "$qt"/docs/screenshots/[0-9][0-9]-*.png; do
    page=$(basename "$picture" .png)
    page=${page#*-}
    ln -sf "$picture" "$out/real/$page.png"
    echo "$page"
done >"$out/pages"
for page in ${PAGES:-$(cat "$out/pages")}; do
    "$binary" --page "$page" --snap "$out/ours/$page.png" --settle --size "${SIZE:-1000x700}" \
        --scale "${SCALE:-1}"
done
