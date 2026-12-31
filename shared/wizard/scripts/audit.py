#!/usr/bin/env python3
"""Fails when a picture that capture.sh made is blank or missing, or when Japanese is drawn without
a Japanese font: audit.py [--no-snap] BINARY DIR.

--no-snap is for a release build, which cannot picture a page by itself: no Japanese check."""
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from xml.sax.saxutils import escape

from PIL import Image, ImageChops

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "shared" / "walkthrough"))
from pixel_audit import stats  # noqa: E402

# A blank window has one colour and no ink.
COLOURS, INK = 40, 0.002
# The letters of the Japanese row of the language page (preview.rs), which is its last row.
JAPANESE = "日本語"
# Tall enough to show that row on every desktop, and more than the height of one row.
SIZE, ROW = "860x1400", 60


def japanese(binary):
    """What is wrong with the Japanese row, or None.

    The language page is pictured with the fonts of this computer, and again without those that
    have Japanese letters. Boxes look the same both times. Only that row may differ, or the
    difference says nothing about it."""
    root = Path(__file__).resolve().parents[3]
    env = dict(os.environ, LANG="en_US.UTF-8", BOOTC_INSTALLER_PRODUCT_NAME="Example OS",
               BOOTC_INSTALLER_BRANDING=str(root / "shared/walkthrough/capture-branding.json"))
    env.pop("LC_ALL", None)
    env.pop("LANGUAGE", None)
    files = set()
    for letter in JAPANESE:
        files.update(subprocess.run(
            ["fc-list", "--format=%{file}\n", f":charset={ord(letter):x}"],
            check=True, capture_output=True, text=True).stdout.splitlines())
    rejected = "".join(f"<glob>{escape(file)}</glob>" for file in sorted(files))
    with tempfile.TemporaryDirectory() as folder:
        config = Path(folder, "no-japanese.conf")
        usual = escape(env.get("FONTCONFIG_FILE", "/etc/fonts/fonts.conf"))
        config.write_text(f"<fontconfig><include>{usual}</include>"
                          f"<selectfont><rejectfont>{rejected}</rejectfont></selectfont></fontconfig>")
        pictures = []
        for name, extra in (("with", {}), ("without", {"FONTCONFIG_FILE": str(config)})):
            file = Path(folder, f"{name}.png")
            subprocess.run([Path(binary).resolve(), "--page", "language", "--snap", file, "--settle",
                            "--size", SIZE, "--scale", "1", "--theme", "light"],
                           check=True, env=env | extra, cwd=root)
            pictures.append(Image.open(file).convert("RGB"))
    box = ImageChops.difference(*pictures).getbbox()
    if box is None:
        return "no Japanese font: the language page is the same without the fonts that have one"
    if box[3] - box[1] > ROW:
        return f"more than the Japanese row differs without the Japanese fonts: {box}"
    return None


def main():
    args = [arg for arg in sys.argv[1:] if arg != "--no-snap"]
    snap = len(args) == len(sys.argv) - 1
    binary, folder = args
    pages = subprocess.run([Path(binary).resolve(), "--list-pages"],
                           check=True, capture_output=True, text=True).stdout.split()
    pictures = sorted(Path(folder).glob("*.png"))
    missing = set(pages) - {file.stem.split("-", 1)[1] for file in pictures}
    bad = [f"no picture of {page}" for page in sorted(missing)]
    for file in pictures:
        image = Image.open(file).convert("RGB")
        pixels = image.load()
        found = stats(*image.size, lambda x, y, pixels=pixels: pixels[x, y])
        print(f"{file.stem}: {found['colours']} colours, {found['ink']:.2%} ink")
        if found["colours"] < COLOURS or found["ink"] < INK:
            bad.append(f"{file.stem} is blank")
    if snap:
        wrong = japanese(binary)
        print(f"Japanese row: {wrong or 'drawn with a Japanese font'}")
        if wrong:
            bad.append(wrong)
    sys.exit("FAIL: " + "; ".join(bad) if bad else 0)


if __name__ == "__main__":
    main()
