"""The application icon is the Noto Emoji fish of tuna-os/branding app-icon/ (pin 0e5aea8c)."""

import hashlib
import json
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ID = "org.tunaos.InstallerXfce"
ICONS = ROOT / "data/icons"
SIZES = (16, 22, 24, 32, 48, 64, 128, 256, 512)

# SHA256SUMS of tuna-os/branding app-icon/ at 0e5aea8c85f443b3e3f0422531cb64797b24aa4b.
SUMS = {
    f"hicolor/scalable/apps/{ID}.svg": "bf89fbbd462068a856afd027333f883f4c44c820788a176240d2a8c5b7b5d02d",
    f"hicolor/symbolic/apps/{ID}-symbolic.svg": "59310a126fc4e486fb6746992148a28f8d947fa4833c02b9afc67be391c21838",
    "LICENSE-noto-emoji-images-Apache-2.0": "611ceab36dae96644ca84e8ace6873821790192bf6f73b0d0624a21b24b4b332",
    "OFL-noto-emoji-font-1.1": "6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2",
}


def test_the_files_are_the_branding_files_byte_for_byte():
    for name, want in SUMS.items():
        assert hashlib.sha256((ICONS / name).read_bytes()).hexdigest() == want, name


def test_every_size_is_a_png_of_that_size():
    for n in SIZES:
        data = (ICONS / f"hicolor/{n}x{n}/apps/{ID}.png").read_bytes()
        assert data[:8] == b"\x89PNG\r\n\x1a\n"
        assert struct.unpack(">II", data[16:24]) == (n, n)


def test_the_old_mark_is_gone():
    assert "master mark" not in (ICONS / f"hicolor/scalable/apps/{ID}.svg").read_text()


def test_the_flatpak_installs_the_icons_and_the_licences():
    manifest = json.loads((ROOT / "flatpak" / f"{ID}.json").read_text())
    commands = "\n".join(manifest["modules"][-1]["build-commands"])
    assert f"hicolor/scalable/apps/{ID}.svg" in commands
    assert f"hicolor/symbolic/apps/{ID}-symbolic.svg" in commands
    assert "for n in 16 22 24 32 48 64 128 256 512" in commands
    assert "LICENSE-noto-emoji-images-Apache-2.0" in commands and "OFL-noto-emoji-font-1.1" in commands
    notice = (ROOT / "NOTICE").read_text()
    assert "Noto Emoji" in notice and "Google LLC" in notice and "Apache License 2.0" in notice
