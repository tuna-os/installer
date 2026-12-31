#!/bin/sh
# variants.sh BINARY DEFAULT OUT: pictures of every page in a small window, at SCALE=2, in the
# dark and in high contrast, in OUT/<variant>, each audited. DEFAULT has the pictures of
# capture.sh as it is. A variant that looks just like them fails: its setting did nothing.
# PYTHON runs the audit; it needs Pillow.
set -eu
binary=$1
default=$2
out=$3
here=$(dirname "$(realpath "$0")")
failed=0

variant() {
    name=$1
    shift
    env "$@" "$here/capture.sh" "$binary" "$out/$name"
    "${PYTHON:-/usr/bin/python3}" "$here/audit.py" --no-snap "$binary" "$out/$name" || failed=1
    differs=0
    for picture in "$out/$name"/*.png; do
        # cmp cannot tell a missing picture from a different one.
        if [ ! -f "$default/${picture##*/}" ]; then
            echo "FAIL: no default picture ${picture##*/}" >&2
            failed=1
            return 0
        fi
        cmp -s "$picture" "$default/${picture##*/}" || differs=1
    done
    if [ "$differs" = 0 ]; then
        echo "FAIL: $name looks like the default on every page" >&2
        failed=1
    fi
}

variant small SIZE=640x480
variant scale2 SCALE=2
variant dark THEME=dark
# What a toolkit on Rune is told when the desktop asks for more contrast.
variant contrast RUNE_INCREASE_CONTRAST=1
exit "$failed"
