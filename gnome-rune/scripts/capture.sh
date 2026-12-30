#!/bin/sh
# capture.sh BINARY DIR: a picture of each page in DIR, filled as tests/gui/capture-screens.py
# fills the ones of the GTK frontend. No display is needed.
set -eu
binary=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
python3 - "$work/probe.json" <<'P'
import json, sys
probe = json.load(open("shared/probe/fixtures/laptop.json"))
probe["live"] = {"is_live": False, "live_image": ""}
json.dump(probe, open(sys.argv[1], "w"))
P
export BOOTC_DEMO=1 BOOTC_CUSTOM_RECIPE="$PWD/recipe.json" LANG=C.UTF-8 \
    BOOTC_INSTALLER_BRANDING="$PWD/shared/walkthrough/capture-branding.json" \
    BOOTC_INSTALLER_PRODUCT_NAME="${BOOTC_INSTALLER_PRODUCT_NAME:-Example OS}" \
    FISHERMAN_IMAGES_PATH="$PWD/shared/walkthrough/capture-catalog.json" \
    BOOTC_INSTALLER_FAKE_PROBE="$work/probe.json"
for page in welcome language keyboard timezone image qr-companion disk encryption user confirm progress \
    recovery-key done requirements-ram requirements-cpu requirements-uefi; do
    "$binary" --page "$page" --snap "$out/$page.png" --settle --size "${SIZE:-990x690}" \
        --scale "${SCALE:-1}"
done
