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
    for picture in "$out/$name"/*.png; do
        cmp -s "$picture" "$default/${picture##*/}" || return 0
    done
    echo "FAIL: $name looks like the default on every page" >&2
    failed=1
}

variant small SIZE=640x480
variant scale2 SCALE=2
variant dark THEME=dark
# What a toolkit on Rune is told when the desktop asks for more contrast.
variant contrast RUNE_INCREASE_CONTRAST=1
exit "$failed"
