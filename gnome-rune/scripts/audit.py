#!/usr/bin/env python3
"""Fails when a picture that capture.sh made is blank or missing: audit.py DIR."""
import sys
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "shared" / "walkthrough"))
from pixel_audit import stats  # noqa: E402

PAGES = 16
# A blank window has one colour and no ink. The emptiest page, the progress, has
# 169 colours and 0.8% ink.
COLOURS, INK = 40, 0.002


def main():
    pictures = sorted(Path(sys.argv[1]).glob("*.png"))
    bad = [f"{len(pictures)} pictures, not {PAGES}"] if len(pictures) != PAGES else []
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
