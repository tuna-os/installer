"""The COSMIC Flatpak can reach every bus name that the installer needs (#472)."""

import json
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
MANIFEST = REPO / "frontends/cosmic/flatpak/org.tunaos.InstallerCosmic.json"

BUS_ARGS = (
    # AccessKit reads org.a11y.Status.ScreenReaderEnabled here; without it no AT-SPI tree is published.
    "--talk-name=org.a11y.Bus",
    "--talk-name=org.freedesktop.Flatpak",
    "--system-talk-name=org.freedesktop.PolicyKit1",
)


class TestCosmicFlatpakPermissions(unittest.TestCase):
    def test_finish_args_name_the_buses(self):
        finish_args = json.loads(MANIFEST.read_text(encoding="utf-8"))["finish-args"]
        for arg in BUS_ARGS:
            with self.subTest(arg=arg):
                self.assertIn(arg, finish_args)


if __name__ == "__main__":
    unittest.main()
