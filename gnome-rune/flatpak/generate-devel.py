#!/usr/bin/env python3
"""Write the Devel manifest of the Rune GNOME Flatpak from the production one.

    python3 gnome-rune/flatpak/generate-devel.py

As flatpak/generate-devel.py does for the shipped one: the app id, the development
permission, and the module that installs the Devel desktop file and icon differ.
tests/unit/test_rune_gnome_flatpak.py fails when the committed file is stale.
"""

import json
import pathlib

HERE = pathlib.Path(__file__).resolve().parent
PRODUCTION = HERE / "org.bootcinstaller.Installer.json"
DEVEL_ID = "org.bootcinstaller.Installer.Devel"
DEVEL = HERE / f"{DEVEL_ID}.json"
APP_ID_ARG = "--env=BOOTC_APP_ID="

DEVEL_ASSETS = {
    "name": "devel-assets",
    "buildsystem": "simple",
    "subdir": "gnome-rune",
    "build-commands": [
        f"install -Dm644 data/{DEVEL_ID}.desktop /app/share/applications/{DEVEL_ID}.desktop",
        (f"install -Dm644 data/{DEVEL_ID}.svg "
         f"/app/share/icons/hicolor/scalable/apps/{DEVEL_ID}.svg"),
    ],
    "sources": [{"type": "dir", "path": "../..", "skip": ["gnome-rune/target"]}],
}


def generated():
    manifest = json.loads(PRODUCTION.read_text(encoding="utf-8"))
    manifest["app-id"] = DEVEL_ID
    manifest["finish-args"] = [APP_ID_ARG + DEVEL_ID if arg.startswith(APP_ID_ARG) else arg
                               for arg in manifest["finish-args"]] + ["--allow=devel"]
    manifest["modules"].append(DEVEL_ASSETS)
    return json.dumps(manifest, indent=2, ensure_ascii=False) + "\n"


if __name__ == "__main__":
    DEVEL.write_text(generated(), encoding="utf-8")
