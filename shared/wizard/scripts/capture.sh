#!/bin/sh
# capture.sh BINARY DIR: a picture of every page in DIR. No display is needed. SCALE, THEME and
# SIZE change them.
set -eu
binary=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/../../.."
export LANG="${LANG_TO_SHOW:-en_US.UTF-8}" \
    BOOTC_INSTALLER_BRANDING="$PWD/shared/walkthrough/capture-branding.json" \
    BOOTC_INSTALLER_PRODUCT_NAME="${BOOTC_INSTALLER_PRODUCT_NAME:-Example OS}"
unset LC_ALL LANGUAGE
number=0
for page in $("$binary" --list-pages); do
    number=$((number + 1))
    "$binary" --page "$page" --snap "$out/$(printf %02d $number)-$page.png" --settle \
        --size "${SIZE:-860x660}" --scale "${SCALE:-1}" --theme "${THEME:-light}"
done
