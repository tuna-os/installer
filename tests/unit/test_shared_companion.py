"""The phone's form is one file, shared/companion/form.html.

The switch to gnome-rune/ (#807) deletes bootc_installer/. The Rune wizard
used to cut the form out of utils/phone_companion.py there, so its build and
workflows must not read from that tree again. Comments may name the old code.
"""
import pathlib
import re

import pytest

ROOT = pathlib.Path(__file__).resolve().parents[2]
FORM = ROOT / "shared" / "companion" / "form.html"

# Each file, and how a line of it starts when it is a comment.
RUNE_READERS = {
    "shared/wizard/build.rs": "//",
    "gnome-rune/flatpak/org.bootcinstaller.Installer.Rune.json": None,
    ".github/workflows/cargo-test-gnome-rune.yml": "#",
    ".github/workflows/flatpak-gnome-rune.yml": "#",
}


@pytest.mark.parametrize("path", sorted(RUNE_READERS))
def test_the_rune_build_does_not_read_bootc_installer(path):
    comment = RUNE_READERS[path]
    lines = (ROOT / path).read_text(encoding="utf-8").splitlines()
    code = [line for line in lines if not (comment and line.lstrip().startswith(comment))]
    assert not [line for line in code if "bootc_installer" in line]


def test_the_form_is_in_shared():
    assert FORM.read_text(encoding="utf-8").startswith("<!DOCTYPE html>")


def test_the_rune_wizard_embeds_the_form():
    source = (ROOT / "shared/wizard/src/companion.rs").read_text(encoding="utf-8")
    assert re.search(r'include_str!\("\.\./\.\./companion/form\.html"\)', source)


def test_no_code_keeps_a_second_copy():
    for tree in ("bootc_installer", "shared/python", "shared/wizard/src"):
        for path in (ROOT / tree).rglob("*"):
            if path.suffix in (".py", ".rs"):
                assert "<!DOCTYPE html>" not in path.read_text(encoding="utf-8"), path
