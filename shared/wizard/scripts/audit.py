#!/usr/bin/env python3
"""Fails when a picture that capture.sh made is blank or missing: audit.py BINARY DIR."""
import subprocess
import sys
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "shared" / "walkthrough"))
from pixel_audit import stats  # noqa: E402

# A blank window has one colour and no ink.
COLOURS, INK = 40, 0.002


def main():
    pages = subprocess.run([Path(sys.argv[1]).resolve(), "--list-pages"],
                           check=True, capture_output=True, text=True).stdout.split()
    pictures = sorted(Path(sys.argv[2]).glob("*.png"))
    missing = set(pages) - {file.stem.split("-", 1)[1] for file in pictures}
    bad = [f"no picture of {page}" for page in sorted(missing)]
    for file in pictures:
        image = Image.open(file).convert("RGB")
        pixels = image.load()
        found = stats(*image.size, lambda x, y, pixels=pixels: pixels[x, y])
        print(f"{file.stem}: {found['colours']} colours, {found['ink']:.2%} ink")
        if found["colours"] < COLOURS or found["ink"] < INK:
            bad.append(f"{file.stem} is blank")
    sys.exit("FAIL: " + "; ".join(bad) if bad else 0)


if __name__ == "__main__":
    main()
