#!/bin/sh
# capture.sh BINARY DIR: a picture of each page in DIR, filled and named as
# frontends/pantheon/tests/gui/capture-screens.py fills and names those of the GTK frontend. No
# display is needed. More pages can follow DIR: `capture.sh BINARY DIR ask-erase log`.
set -eu
binary=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
shift 2
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
python3 - "$work/probe.json" <<'P'
import json, sys
probe = json.load(open("shared/probe/fixtures/laptop.json"))
probe["live"] = {"is_live": False, "live_image": ""}
probe["offline"] = {"images": []}
del probe["bootc_store"]
json.dump(probe, open(sys.argv[1], "w"))
P
export TUNA_INSTALLER_DRY_RUN=1 TUNA_INSTALLER_BACKEND=legacy LANG=C.UTF-8 \
    BOOTC_INSTALLER_BRANDING="$PWD/shared/walkthrough/capture-branding.json" \
    BOOTC_INSTALLER_PRODUCT_NAME="${BOOTC_INSTALLER_PRODUCT_NAME:-Example OS}" \
    FISHERMAN_IMAGES_PATH="$PWD/shared/walkthrough/capture-catalog.json" \
    BOOTC_INSTALLER_FAKE_PROBE="$work/probe.json"
# picture PAGE FILE
picture() {
    "$binary" --page "$1" --theme light --snap "$out/$2.png" --settle \
        --size "${SIZE:-760x560}" --scale "${SCALE:-1}"
}
if [ $# -gt 0 ]; then
    for page; do picture "$page" "$page"; done
    exit
fi
number=0
for page in welcome language keyboard timezone network prerelease eula source rst destination \
    wipe setup identity confirm progress recovery handoff done; do
    number=$((number + 1))
    picture "$page" "$(printf %02d-%s "$number" "$page")"
done
picture recovery-key 19-recovery
picture cancelled 20-cancelled
