"""The desktop entry, the metainfo and the icon name no product.

CLAUDE.md: no product name in a frontend. The KDE, COSMIC and Niri desktop
files say "Install TunaOS"; this one must not. The neutral form is the one
the GNOME frontend uses ("Installer", "bootc"): the product comes from
branding.json at run time. The app id (org.tunaos.InstallerPantheon) is the
Flatpak identity, not a displayed name.
"""

import pathlib
import re
import shutil
import subprocess
import xml.etree.ElementTree as ET

import pytest

DATA = pathlib.Path(__file__).resolve().parents[1] / "data"
DESKTOP = DATA / "org.tunaos.InstallerPantheon.desktop"
METAINFO = DATA / "org.tunaos.InstallerPantheon.metainfo.xml"
ICON = DATA / "icons/hicolor/scalable/apps/org.tunaos.InstallerPantheon.svg"

# The catalog's families and the images a product is built on: any of them in
# a file that every product ships is a hardcoded product.
PRODUCT = re.compile(
    r"tunaos|bluefin|aurora|bazzite|yellowfin|albacore|bonito|skipjack|"
    r"fedora|centos|almalinux|ubuntu|debian", re.I)


def _desktop_fields():
    fields = {}
    for line in DESKTOP.read_text(encoding="utf-8").splitlines():
        key, sep, value = line.partition("=")
        if sep:
            fields[key.strip()] = value.strip()
    return fields


def test_the_desktop_entry_names_no_product():
    fields = _desktop_fields()
    for key in ("Name", "Comment", "Keywords", "GenericName"):
        assert not PRODUCT.search(fields.get(key, "")), f"{key}={fields[key]}"
    assert fields["Name"], "the entry has a name"
    assert fields["Exec"] == "tuna-installer-pantheon"
    assert fields["Icon"] == "org.tunaos.InstallerPantheon"


def test_the_metainfo_names_no_product():
    root = ET.parse(METAINFO).getroot()
    shown = []
    for tag in ("name", "summary", "description", "developer", "keywords", "caption"):
        for element in root.iter(tag):
            shown.append("".join(element.itertext()))
    assert shown, "the metainfo has text"
    for text in shown:
        assert not PRODUCT.search(text), text
    assert root.findtext("id") == "org.tunaos.InstallerPantheon"


def test_the_metainfo_says_it_is_not_for_appcenter():
    root = ET.parse(METAINFO).getroot()
    description = " ".join("".join(p.itertext()) for p in root.find("description"))
    assert "not intended for AppCenter" in " ".join(description.split())


def test_the_icon_names_no_product():
    svg = ICON.read_text(encoding="utf-8")
    assert not PRODUCT.search(svg)
    assert "aria-label" in svg


def test_desktop_file_validates():
    if not shutil.which("desktop-file-validate"):
        pytest.skip("desktop-file-validate is not installed")
    done = subprocess.run(["desktop-file-validate", str(DESKTOP)],
                          capture_output=True, text=True)
    assert done.returncode == 0, done.stdout + done.stderr


def test_metainfo_validates():
    if not shutil.which("appstreamcli"):
        pytest.skip("appstreamcli is not installed")
    done = subprocess.run(["appstreamcli", "validate", "--no-net", str(METAINFO)],
                          capture_output=True, text=True)
    assert done.returncode == 0, done.stdout + done.stderr
