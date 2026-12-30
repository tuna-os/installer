#!/bin/sh
# capture.sh BINARY DIR: the pictures of frontends/xfce/docs/screenshots in DIR, filled as that
# frontend's tests/gui/capture-screens.py fills them. No display is needed.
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
# Nothing is on this computer yet, as the harness has it.
probe["offline"] = {"stores": [], "images": []}
del probe["bootc_store"]
json.dump(probe, open(sys.argv[1], "w"))
P
export TUNA_INSTALLER_DRY_RUN=1 TUNA_INSTALLER_BACKEND=legacy LANG=en_US.UTF-8 \
    BOOTC_INSTALLER_BRANDING="$PWD/shared/walkthrough/capture-branding.json" \
    BOOTC_INSTALLER_PRODUCT_NAME="${BOOTC_INSTALLER_PRODUCT_NAME:-Example OS}" \
    FISHERMAN_IMAGES_PATH="$PWD/shared/walkthrough/capture-catalog.json" \
    BOOTC_INSTALLER_FAKE_PROBE="$work/probe.json"
unset LC_ALL
snap() {
    "$binary" --page "$1" --snap "$out/$2.png" --settle --size "${3:-800x600}" \
        --scale "${SCALE:-1}" --theme "${THEME:-light}"
}
snap welcome 01-welcome
snap language 02-language
snap keyboard 03-keyboard
snap timezone 04-timezone
snap network 05-network
snap prerelease 06-prerelease
snap eula 07-eula
snap source 08-source
snap rst 09-rst
snap destination 10-destination
snap wipe 11-wipe
snap setup 12-setup
snap identity 13-identity
snap confirm 14-confirm
snap progress 15-progress
snap recovery 16-recovery
snap handoff 17-handoff
snap done 18-done
snap recovery-key 19-recovery
snap cancelled 20-cancelled
# The GTK frontend's harness takes no pictures of these.
for gate in ram cpu uefi; do
    snap "requirements-$gate" "requirements-$gate" 440x200
done
