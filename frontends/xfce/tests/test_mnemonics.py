"""Alt+letter on the buttons of the gate windows and dialogs (Xfce
HIG-AUDIT finding 7). A window must not give one letter to two buttons: GTK
would cycle between them instead of activating one. Back, Next, Cancel,
Close and Restart have no mnemonic yet: their plain msgids are translated in
po/fr.po and an underscore msgid would lose that until a translator adds it."""

import os
import re
import sys

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk  # noqa: E402

XFCE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, XFCE)

from tuna_installer_xfce import gates  # noqa: E402

NO_KEY = (0, 0xFFFFFF)


def _buttons(widget):
    found = []
    if isinstance(widget, Gtk.Button) and not isinstance(widget, Gtk.LinkButton):
        found.append(widget)
    if isinstance(widget, Gtk.Container):
        widget.foreach(lambda child: found.extend(_buttons(child)))
    return found


def _keys(root):
    """Mnemonic keyvals of the buttons under `root` that have one."""
    keys = []
    for button in _buttons(root):
        label = button.get_child()
        if isinstance(label, Gtk.Label) and label.get_mnemonic_keyval() not in NO_KEY:
            keys.append(label.get_mnemonic_keyval())
    return keys


def _assert_unique(root):
    keys = _keys(root)
    assert keys
    assert len(set(keys)) == len(keys), keys


def test_gate_windows_have_unique_mnemonics():
    for build in gates.GATE_BUILDERS.values():
        win = build()
        try:
            _assert_unique(win)
        finally:
            win.destroy()


def test_dialogs_have_unique_mnemonics():
    for dialog in (gates.PoweroffDialog(None), gates.InstallLogDialog(None),
                   gates.ConfirmExitDialog(None), gates.ConfirmCancelDialog(None)):
        try:
            _assert_unique(dialog)
        finally:
            dialog.destroy()


def test_no_mnemonic_msgid_hides_a_translation():
    """A msgid with a mnemonic underscore must not replace a translated one."""
    po = open(os.path.join(XFCE, "po", "fr.po"), encoding="utf-8").read()
    translated = {m.group(1) for m in re.finditer(
        r'^msgid "([^"]+)"\nmsgstr "[^"]', po, re.M)}
    sources = ""
    for name in ("app.py", "gates.py", "pages.py"):
        with open(os.path.join(XFCE, "tuna_installer_xfce", name), encoding="utf-8") as f:
            sources += f.read()
    for msgid in set(re.findall(r'_\("([^"]*_[^"]*)"\)', sources)):
        assert msgid.replace("_", "", 1) not in translated, msgid
