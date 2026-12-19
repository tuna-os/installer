"""The trawl line: brand colour, the high-contrast fallback, and its role
for assistive technology (Xfce HIG-AUDIT findings 8 and 10)."""

import os
import sys

import gi
import pytest

gi.require_version("Gtk", "3.0")
gi.require_version("Atk", "1.0")
from gi.repository import Atk, Gtk  # noqa: E402

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from tuna_installer_xfce import trawlline  # noqa: E402


@pytest.mark.parametrize("name,expected", [
    ("HighContrast", True), ("HighContrastInverse", True),
    ("Adwaita-HighContrast", True), ("high-contrast", True),
    ("Greybird", False), ("Adwaita", False), ("", False), (None, False)])
def test_high_contrast_theme_names(name, expected):
    assert trawlline.is_high_contrast(name) is expected


def test_accent_follows_the_theme(monkeypatch):
    settings = Gtk.Settings.get_default()
    line = trawlline.TrawlLine(5)
    fg = Gtk.StyleContext().get_color(Gtk.StateFlags.NORMAL)
    old = settings.get_property("gtk-theme-name")
    try:
        settings.set_property("gtk-theme-name", "HighContrast")
        assert line._accent(fg) == (fg.red, fg.green, fg.blue)
        settings.set_property("gtk-theme-name", "Greybird")
        assert line._accent(fg) == trawlline.SONAR
    finally:
        settings.set_property("gtk-theme-name", old)


def test_the_drawing_is_not_announced_as_a_drawing_area():
    role = trawlline.TrawlLine(5).get_accessible().get_role()
    assert role == Atk.Role.FILLER
