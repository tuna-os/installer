"""The password reveal icon falls back to a freedesktop name when the icon
theme has no GNOME view-reveal/view-conceal (HIG-AUDIT finding 15)."""

import os
import sys

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk  # noqa: E402

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from tuna_installer_xfce import pages  # noqa: E402


class _Theme:
    def __init__(self, names):
        self.names = names

    def has_icon(self, name):
        return name in self.names


def test_gnome_names_when_the_theme_has_them(monkeypatch):
    theme = _Theme({"view-reveal-symbolic", "view-conceal-symbolic"})
    monkeypatch.setattr(Gtk.IconTheme, "get_default", staticmethod(lambda: theme))
    assert pages.reveal_icon_name(False) == "view-reveal-symbolic"
    assert pages.reveal_icon_name(True) == "view-conceal-symbolic"


def test_freedesktop_name_when_it_does_not(monkeypatch):
    theme = _Theme({"dialog-password"})
    monkeypatch.setattr(Gtk.IconTheme, "get_default", staticmethod(lambda: theme))
    assert pages.reveal_icon_name(False) == "dialog-password"
    assert pages.reveal_icon_name(True) == "dialog-password"


def test_toggle_keeps_a_tooltip_with_either_icon():
    entry = pages.password_entry()
    pages.toggle_reveal(entry)
    assert entry.get_visibility()
    assert entry.get_icon_tooltip_text(Gtk.EntryIconPosition.SECONDARY) == "Hide"
