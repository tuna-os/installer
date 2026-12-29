"""Regression tests for main_window.py navigation — no display required.

Covers the carousel navigation helpers (next/back) to ensure they
handle pages that lack a ``delta`` attribute gracefully.

Regression test for:
  AttributeError: 'BootcProgress' object has no attribute 'delta'
  which prevented start() from ever being called, causing blank logs.
"""
import ast
import importlib
import os
import sys
import types
import unittest
from unittest.mock import MagicMock


sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", ".."))

_MAIN_WINDOW_PATH = os.path.join(
    os.path.dirname(__file__), "..", "..", "bootc_installer", "windows", "main_window.py"
)


class TestDeltaAccessSafety(unittest.TestCase):
    """Verify that next() and back() use getattr for page.delta access.

    Direct attribute access (page.delta) crashes on pages like BootcProgress
    that don't define a delta attribute. The fix is getattr(page, 'delta', False).
    """

    def test_no_bare_page_dot_delta_in_next_or_back(self):
        """Source code must not use 'page.delta' — must use getattr()."""
        with open(_MAIN_WINDOW_PATH) as f:
            source = f.read()

        tree = ast.parse(source)

        bare_accesses = []
        for node in ast.walk(tree):
            # Look for `page.delta` attribute access (not inside getattr)
            if isinstance(node, ast.Attribute) and node.attr == "delta":
                if isinstance(node.value, ast.Name) and node.value.id == "page":
                    # Check parent — if it's inside a getattr call, that's fine
                    bare_accesses.append(node.lineno)

        # getattr(page, "delta", False) produces an ast.Call with ast.Name("getattr"),
        # not an ast.Attribute node, so any ast.Attribute for page.delta is bare.
        self.assertEqual(
            bare_accesses, [],
            f"Found bare page.delta access at lines {bare_accesses}. "
            f"Use getattr(page, 'delta', False) instead to avoid AttributeError "
            f"on pages like BootcProgress that don't define delta."
        )

    def test_getattr_pattern_works_without_delta(self):
        """getattr fallback returns False for objects without delta."""
        class NoDeltaPage:
            pass
        page = NoDeltaPage()
        self.assertFalse(getattr(page, "delta", False))

    def test_getattr_pattern_works_with_delta_true(self):
        """getattr returns the actual value when delta exists."""
        class DeltaPage:
            delta = True
        page = DeltaPage()
        self.assertTrue(getattr(page, "delta", False))

    def test_getattr_pattern_works_with_delta_false(self):
        """getattr returns False when delta exists but is False."""
        class DeltaPage:
            delta = False
        page = DeltaPage()
        self.assertFalse(getattr(page, "delta", False))


def _import_main_window_fresh():
    gi_mod = types.ModuleType("gi")
    gi_mod.require_version = lambda *a, **kw: None
    repo_mod = types.ModuleType("gi.repository")

    class _Template:
        def __call__(self, *args, **kwargs):
            return lambda cls: cls

        def Child(self, *args, **kwargs):
            return MagicMock()

    class _StubBase:
        pass

    gtk_mod = types.ModuleType("gi.repository.Gtk")
    gtk_mod.Template = _Template()
    gtk_mod.Bin = _StubBase
    gtk_mod.Box = _StubBase
    adw_mod = types.ModuleType("gi.repository.Adw")
    adw_mod.ApplicationWindow = _StubBase
    adw_mod.Bin = _StubBase
    glib_mod = MagicMock()

    for name, mod in [("Gtk", gtk_mod), ("Adw", adw_mod), ("GLib", glib_mod)]:
        setattr(repo_mod, name, mod)
        sys.modules[f"gi.repository.{name}"] = mod
    gi_mod.repository = repo_mod
    sys.modules["gi"] = gi_mod
    sys.modules["gi.repository"] = repo_mod

    stub_names = [
        "bootc_installer.core.system",
        "bootc_installer.utils.copy",
        "bootc_installer.utils.builder",
        "bootc_installer.utils.finals",
        "bootc_installer.utils.processor",
        "bootc_installer.views.confirm",
        "bootc_installer.views.done",
        "bootc_installer.views.progress",
        "bootc_installer.views.recovery_key",
    ]
    originals = {
        name: sys.modules.get(name)
        for name in [
            "gi", "gi.repository", "gi.repository.Gtk", "gi.repository.Adw",
            "gi.repository.GLib", *stub_names,
        ]
    }
    for name in stub_names:
        sys.modules[name] = MagicMock()
    sys.modules.pop("bootc_installer.windows.main_window", None)
    pkg = sys.modules.get("bootc_installer.windows")
    if pkg and hasattr(pkg, "main_window"):
        delattr(pkg, "main_window")
    try:
        return importlib.import_module("bootc_installer.windows.main_window")
    finally:
        for name, orig in originals.items():
            if orig is None:
                sys.modules.pop(name, None)
            else:
                sys.modules[name] = orig


class TestRetryInstallation(unittest.TestCase):
    """Verify retry_installation returns interactive installs to confirm summary."""

    def _make_window(self, mod, *, running=False, autoinstall=None):
        win = mod.BootcWindow.__new__(mod.BootcWindow)
        win.install_running = MagicMock(return_value=running)
        win._BootcWindow__autoinstall_recipe = autoinstall
        win._BootcWindow__view_confirm = MagicMock()
        win.update_finals = MagicMock()
        win._BootcWindow__go_to_page = MagicMock()
        win.on_installation_confirmed = MagicMock()
        win._start_autoinstall = MagicMock()
        return win

    def test_interactive_retry_returns_to_confirm_without_reinstalling(self):
        mod = _import_main_window_fresh()
        win = self._make_window(mod)
        mod.BootcWindow.retry_installation(win)
        win.update_finals.assert_called_once_with()
        win._BootcWindow__go_to_page.assert_called_once_with(win._BootcWindow__view_confirm)
        win.on_installation_confirmed.assert_not_called()
        self.assertFalse(hasattr(mod, "REPLAN_CODES"))
        with open(_MAIN_WINDOW_PATH, encoding="utf-8") as fh:
            self.assertNotIn("__last_failure_code", fh.read())

    def test_autoinstall_retry_restarts_autoinstall(self):
        mod = _import_main_window_fresh()
        win = self._make_window(mod, autoinstall="/etc/autoinstall.json")
        mod.BootcWindow.retry_installation(win)
        win._start_autoinstall.assert_called_once_with()
        win._BootcWindow__go_to_page.assert_not_called()

    def test_retry_ignored_while_install_running(self):
        mod = _import_main_window_fresh()
        win = self._make_window(mod, running=True)
        mod.BootcWindow.retry_installation(win)
        win.update_finals.assert_not_called()
        win._BootcWindow__go_to_page.assert_not_called()
        win.on_installation_confirmed.assert_not_called()

    def test_install_recovery_key_property_returns_stored_key(self):
        mod = _import_main_window_fresh()
        win = self._make_window(mod)
        win._BootcWindow__install_recovery_key = "mkta-rdcw-nnhu-fnbx"
        self.assertEqual(mod.BootcWindow.install_recovery_key.fget(win), "mkta-rdcw-nnhu-fnbx")


if __name__ == "__main__":
    unittest.main()
