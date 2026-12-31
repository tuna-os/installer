#!/bin/sh
# flatpak-pictures.sh APP_ID THEME DIR: a picture of every page of an installed Flatpak in DIR,
# which must be below a folder that the sandbox sees (not /tmp). It fails when the sandbox does
# not see the host's icon theme THEME or the product logo, or does not draw the logo. It writes a
# test product to /etc and /usr/share of this computer, with sudo: for CI. The bundle is a
# release build, which has no --snap, so it pictures real windows: run it under
# xvfb-run, with -noreset and a screen larger than the window.
set -eu
app=$1
theme=$2
out=$3
here=$(dirname "$(realpath "$0")")
logo=/usr/share/bootc-installer-test/logo.svg

sudo mkdir -p /etc/bootc-installer "$(dirname "$logo")"
printf '{"name":"Example OS","logo":"%s"}\n' "$logo" |
    sudo tee /etc/bootc-installer/branding.json >/dev/null
# A colour that no theme and no desktop draws with, so that it can be found in the picture.
printf '%s\n' '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64"><path fill="#ff00ff" d="M0 0h64v64H0z"/></svg>' |
    sudo tee "$logo" >/dev/null

# shellcheck disable=SC2016 # the sandbox expands it
flatpak run --user --command=sh "$app" -c '
    for file in /run/host/etc/bootc-installer/branding.json "/run/host$2"; do
        [ -r "$file" ] || { echo "FAIL: the sandbox does not see $file"; exit 1; }
    done
    IFS=:
    for dir in $XDG_DATA_DIRS; do
        [ -d "$dir/icons/$1" ] || continue
        [ "$dir" = /run/host/usr/share ] && exit 0
        echo "FAIL: the theme $1 comes from $dir, not from the host"; exit 1
    done
    echo "FAIL: no theme $1 in $XDG_DATA_DIRS"; exit 1
' sh "$theme" "$logo"

mkdir -p "$out"
binary="$out/run"
printf '#!/bin/sh\nexec flatpak run --user %s "$@"\n' "$app" >"$binary"
chmod +x "$binary"
python3 "$here/window-pictures.py" "$binary" "$out"
python3 "$here/audit.py" --no-snap "$binary" "$out"
python3 - "$out/01-welcome.png" <<'PY'
import sys

from PIL import Image

colours = Image.open(sys.argv[1]).convert("RGB").getcolors(1 << 24)
found = sum(n for n, (r, g, b) in colours if r > 240 and g < 15 and b > 240)
print(f"{found} pixels of the product logo")
sys.exit(0 if found > 500 else "FAIL: the welcome page does not show the product logo")
PY
rm "$binary"
