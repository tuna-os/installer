"""Code outside the shipped GNOME frontend reads nothing from the root data/.

The switch to gnome-rune/ (#807) deletes data/. The app icon that the KDE and
COSMIC captures and the Rune GNOME Flatpak also use is in shared/icons/.
"""
import pathlib
import re

import pytest

ROOT = pathlib.Path(__file__).resolve().parents[2]
ICON = "hicolor/scalable/apps/org.bootcinstaller.Installer.svg"

# A path that climbs out to the root data/ (a frontend's own data/ is written
# without "../"), or a workflow path filter on it.
ROOT_DATA = {
    "frontends/kde/CMakeLists.txt": r"\.\./data/",
    "frontends/cosmic/src/capture.rs": r"\.\./data/",
    "gnome-rune/flatpak/org.bootcinstaller.Installer.Rune.json": r"\.\./data/",
    ".github/workflows/cargo-test-gnome-rune.yml": r"""["' ]data/""",
    ".github/workflows/flatpak-gnome-rune.yml": r"""["' ]data/""",
}


@pytest.mark.parametrize("path", sorted(ROOT_DATA))
def test_it_does_not_read_the_root_data_directory(path):
    text = (ROOT / path).read_text(encoding="utf-8")
    assert not re.findall(ROOT_DATA[path], text)


def test_the_app_icon_is_in_shared_icons_only():
    assert (ROOT / "shared" / "icons" / ICON).is_file()
    assert not (ROOT / "data" / "icons" / ICON).exists()


def test_the_shipped_gnome_build_installs_it():
    meson = (ROOT / "data" / "icons" / "meson.build").read_text(encoding="utf-8")
    assert "join_paths('..', '..', 'shared', 'icons', scalable_dir, 'org.bootcinstaller.Installer.svg')" in meson
