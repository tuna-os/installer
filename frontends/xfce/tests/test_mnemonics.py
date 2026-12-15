"""Alt+letter reaches the buttons of the wizard bar, the gate windows and
the dialogs (Xfce HIG-AUDIT finding 7). A window must not give one letter to
two buttons: GTK would cycle between them instead of activating one."""

import os
import sys

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk  # noqa: E402

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from tuna_installer_xfce import app, gates  # noqa: E402


def _buttons(widget):
    found = []
    if isinstance(widget, Gtk.Button) and not isinstance(widget, Gtk.LinkButton):
        found.append(widget)
    if isinstance(widget, Gtk.Container):
        widget.foreach(lambda child: found.extend(_buttons(child)))
    return found


def _keys(root):
    """{button label: mnemonic keyval} for the buttons under `root`."""
    out = {}
    for button in _buttons(root):
        label = button.get_child()
        key = label.get_mnemonic_keyval() if isinstance(label, Gtk.Label) else 0
        out[button.get_label()] = key
    return out


def _assert_reachable(root):
    keys = _keys(root)
    assert keys
    for text, key in keys.items():
        assert key not in (0, 0xFFFFFF), "no mnemonic: %r" % text
    assert len(set(keys.values())) == len(keys), keys


def test_wizard_bar_has_mnemonics():
    win = app.InstallerWindow(None)
    try:
        # Next carries branding copy on the welcome page (no underscore
        # there); it must still read underscores where the text has one.
        assert win.back_btn.get_child().get_mnemonic_keyval() not in (0, 0xFFFFFF)
        assert win.next_btn.get_use_underline()
        win.next_btn.set_label("_Next")
        assert win.back_btn.get_child().get_mnemonic_keyval() != \
            win.next_btn.get_child().get_mnemonic_keyval()
    finally:
        win.destroy()


def test_gate_windows_have_unique_mnemonics():
    for build in gates.GATE_BUILDERS.values():
        win = build()
        try:
            _assert_reachable(win)
        finally:
            win.destroy()


def test_dialogs_have_unique_mnemonics():
    for dialog in (gates.PoweroffDialog(None), gates.InstallLogDialog(None),
                   gates.ConfirmExitDialog(None), gates.ConfirmCancelDialog(None)):
        try:
            _assert_reachable(dialog)
        finally:
            dialog.destroy()
