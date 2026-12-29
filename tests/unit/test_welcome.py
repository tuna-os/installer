"""Unit tests for welcome.py logic that do not require a GTK display."""

import importlib
import os
import sys
import types
import unittest
from unittest.mock import MagicMock, patch


sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", ".."))


class _DummyTemplate:
    @staticmethod
    def Child(*args, **kwargs):
        return None

    def __init__(self, **kwargs):
        pass

    def __call__(self, cls):
        return cls


def _mock_welcome_imports():
    gi = types.ModuleType("gi")
    gi.require_version = lambda *args, **kwargs: None

    gi_repository = types.ModuleType("gi.repository")
    adw = types.ModuleType("Adw")
    adw.Bin = object
    gtk = types.ModuleType("Gtk")
    gtk.Template = _DummyTemplate
    glib = types.ModuleType("GLib")
    gi_repository.Adw = adw
    gi_repository.GLib = glib
    gi_repository.Gtk = gtk

    done = types.ModuleType("bootc_installer.views.done")
    done.apply_icon = lambda *args, **kwargs: None

    dialog_poweroff = types.ModuleType("bootc_installer.windows.dialog_poweroff")
    dialog_poweroff.BootcPoweroffDialog = type("BootcPoweroffDialog", (), {"show": lambda self: None})

    return {
        "gi": gi,
        "gi.repository": gi_repository,
        "gi.repository.Adw": adw,
        "gi.repository.GLib": glib,
        "gi.repository.Gtk": gtk,
        "bootc_installer.views.done": done,
        "bootc_installer.windows.dialog_poweroff": dialog_poweroff,
    }


class _FakePath:
    def __init__(self, fs, path):
        self._fs = fs
        self._path = path

    def glob(self, pattern):
        matches = self._fs.get("globs", {}).get((self._path, pattern), [])
        return [_FakePath(self._fs, match) for match in matches]

    def __truediv__(self, name):
        return _FakePath(self._fs, f"{self._path.rstrip('/')}/{name}")

    def exists(self):
        return self._path in self._fs.get("exists", set())

    def read_text(self):
        try:
            return self._fs.get("text", {})[self._path]
        except KeyError as exc:
            raise OSError(self._path) from exc


class TestWelcomeBluetoothLogic(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with patch.dict(sys.modules, _mock_welcome_imports()):
            import bootc_installer.defaults.welcome as mod
            cls.mod = importlib.reload(mod)

    def test_detection_false_without_bluetooth_adapter(self):
        fs = {"globs": {("/sys/class/bluetooth", "hci*"): []}}

        with patch.object(self.mod.pathlib, "Path", side_effect=lambda path: _FakePath(fs, path)):
            self.assertFalse(self.mod._needs_bluetooth_pairing())

    def test_detection_false_when_usb_hid_present(self):
        fs = {
            "globs": {
                ("/sys/class/bluetooth", "hci*"): ["/sys/class/bluetooth/hci0"],
                ("/sys/class/input", "event*"): ["/sys/class/input/event0"],
            },
            "exists": {
                "/sys/class/input/event0/device",
                "/sys/class/input/event0/device/phys",
                "/sys/class/input/event0/device/capabilities/ev",
            },
            "text": {
                "/sys/class/input/event0/device/phys": "usb-0000:00:14.0-3/input0\n",
                "/sys/class/input/event0/device/capabilities/ev": "6\n",
            },
        }

        with patch.object(self.mod.pathlib, "Path", side_effect=lambda path: _FakePath(fs, path)):
            self.assertFalse(self.mod._needs_bluetooth_pairing())

    def test_detection_true_when_only_bluetooth_input_exists(self):
        fs = {
            "globs": {
                ("/sys/class/bluetooth", "hci*"): ["/sys/class/bluetooth/hci0"],
                ("/sys/class/input", "event*"): ["/sys/class/input/event0"],
            },
            "exists": {
                "/sys/class/input/event0/device",
                "/sys/class/input/event0/device/phys",
                "/sys/class/input/event0/device/capabilities/ev",
            },
            "text": {
                "/sys/class/input/event0/device/phys": "bluetooth-input/input0\n",
                "/sys/class/input/event0/device/capabilities/ev": "6\n",
            },
        }

        with patch.object(self.mod.pathlib, "Path", side_effect=lambda path: _FakePath(fs, path)):
            self.assertTrue(self.mod._needs_bluetooth_pairing())

    def test_bluetooth_row_opens_the_host_settings(self):
        with patch.object(self.mod, "open_bluetooth_settings") as opener:
            self.mod.BootcDefaultWelcome._BootcDefaultWelcome__on_bluetooth_clicked(object(), None)
        opener.assert_called_once_with()

    def test_detection_skips_device_without_device_path(self):
        """When device_path does not exist, the device is skipped (line 40 continue)."""
        fs = {
            "globs": {
                ("/sys/class/bluetooth", "hci*"): ["/sys/class/bluetooth/hci0"],
                ("/sys/class/input", "event*"): ["/sys/class/input/event0"],
            },
            "exists": set(),
        }
        with patch.object(self.mod.pathlib, "Path", side_effect=lambda path: _FakePath(fs, path)):
            self.assertTrue(self.mod._needs_bluetooth_pairing())

    def test_detection_skips_device_without_phys_file(self):
        """When phys_file does not exist, the device is skipped (line 44 continue)."""
        fs = {
            "globs": {
                ("/sys/class/bluetooth", "hci*"): ["/sys/class/bluetooth/hci0"],
                ("/sys/class/input", "event*"): ["/sys/class/input/event0"],
            },
            "exists": {"/sys/class/input/event0/device"},
        }
        with patch.object(self.mod.pathlib, "Path", side_effect=lambda path: _FakePath(fs, path)):
            self.assertTrue(self.mod._needs_bluetooth_pairing())

    def test_detection_skips_device_when_phys_read_fails(self):
        """When phys_file.read_text() raises OSError, continue (lines 48-49)."""
        fs = {
            "globs": {
                ("/sys/class/bluetooth", "hci*"): ["/sys/class/bluetooth/hci0"],
                ("/sys/class/input", "event*"): ["/sys/class/input/event0"],
            },
            "exists": {
                "/sys/class/input/event0/device",
                "/sys/class/input/event0/device/phys",
            },
        }
        with patch.object(self.mod.pathlib, "Path", side_effect=lambda path: _FakePath(fs, path)):
            self.assertTrue(self.mod._needs_bluetooth_pairing())

    def test_detection_skips_device_without_cap_file(self):
        """When cap_file does not exist, the device is skipped (line 56 continue)."""
        fs = {
            "globs": {
                ("/sys/class/bluetooth", "hci*"): ["/sys/class/bluetooth/hci0"],
                ("/sys/class/input", "event*"): ["/sys/class/input/event0"],
            },
            "exists": {
                "/sys/class/input/event0/device",
                "/sys/class/input/event0/device/phys",
            },
            "text": {
                "/sys/class/input/event0/device/phys": "usb-0000:00:14.0/input0\n",
            },
        }
        with patch.object(self.mod.pathlib, "Path", side_effect=lambda path: _FakePath(fs, path)):
            self.assertTrue(self.mod._needs_bluetooth_pairing())

    def test_detection_skips_device_when_caps_read_fails(self):
        """When cap_file.read_text() raises OSError, continue (lines 60-61)."""
        fs = {
            "globs": {
                ("/sys/class/bluetooth", "hci*"): ["/sys/class/bluetooth/hci0"],
                ("/sys/class/input", "event*"): ["/sys/class/input/event0"],
            },
            "exists": {
                "/sys/class/input/event0/device",
                "/sys/class/input/event0/device/phys",
                "/sys/class/input/event0/device/capabilities/ev",
            },
            "text": {
                "/sys/class/input/event0/device/phys": "usb-0000:00:14.0/input0\n",
            },
        }
        with patch.object(self.mod.pathlib, "Path", side_effect=lambda path: _FakePath(fs, path)):
            self.assertTrue(self.mod._needs_bluetooth_pairing())

    def test_get_finals_returns_empty(self):
        """get_finals() returns an empty dict."""
        fake = object.__new__(self.mod.BootcDefaultWelcome)
        self.assertEqual(fake.get_finals(), {})

    def test_should_show_always_true(self):
        """should_show always returns True."""
        fake = object.__new__(self.mod.BootcDefaultWelcome)
        self.assertTrue(fake.should_show({}))

    def test_install_subtitle_states_50_gib_minimum(self):
        subtitle = self.mod._format_install_subtitle("Installs to your internal disk.")
        self.assertIn("Installs to your internal disk.", subtitle)
        self.assertIn("50 GiB", subtitle)

    def test_install_subtitle_handles_empty_and_existing_minimum(self):
        self.assertIn("50 GiB", self.mod._format_install_subtitle(""))
        existing = "Installs to a disk of at least 50 GiB."
        self.assertEqual(self.mod._format_install_subtitle(existing), existing)

    def test_retranslate_updates_install_row_and_static_controls(self):
        page = object.__new__(self.mod.BootcDefaultWelcome)
        page._BootcDefaultWelcome__distro_info = {"name": "TunaOS"}
        page._BootcDefaultWelcome__window = types.SimpleNamespace(recipe={})
        page.row_install = MagicMock()
        page.row_bluetooth = MagicMock()
        page.row_poweroff = MagicMock()
        screen_reader = MagicMock()
        page.btn_credits = MagicMock()
        page.btn_credits.get_prev_sibling.return_value = screen_reader

        translations = {
            "Requires a disk of at least 50 GiB.": "Erfordert mindestens 50 GiB.",
            "Connect Bluetooth Devices": "Bluetooth-Geräte verbinden",
            "Pair your keyboard or mouse to continue": "Tastatur oder Maus koppeln",
            "Power Off": "Ausschalten",
            "Press Super+Alt+S to enable the screen reader": "Bildschirmleser aktivieren",
            "Credits": "Danksagungen",
        }
        with patch.object(self.mod, "_", side_effect=lambda s: translations.get(s, s)):
            page.retranslate()

        page.row_install.set_title.assert_called_once_with("Install TunaOS")
        page.row_install.set_subtitle.assert_called_once_with(
            "Installs to your internal disk. Erfordert mindestens 50 GiB."
        )
        page.row_bluetooth.set_title.assert_called_once_with("Bluetooth-Geräte verbinden")
        page.row_bluetooth.set_subtitle.assert_called_once_with("Tastatur oder Maus koppeln")
        page.row_poweroff.set_title.assert_called_once_with("Ausschalten")
        screen_reader.set_label.assert_called_once_with("Bildschirmleser aktivieren")
        page.btn_credits.set_label.assert_called_once_with("Danksagungen")

    def test_retranslate_uses_window_branding_copy_for_install_row(self):
        page = object.__new__(self.mod.BootcDefaultWelcome)
        page._BootcDefaultWelcome__distro_info = {}
        page._BootcDefaultWelcome__window = types.SimpleNamespace(
            recipe={
                "branding": {
                    "name": "AcmeOS",
                    "copy": {
                        "welcome_install": "Deploy {name}",
                        "welcome_install_subtitle": "Writes {name} to disk.",
                    },
                }
            }
        )
        page.row_install = MagicMock()
        page.row_bluetooth = MagicMock()
        page.row_poweroff = MagicMock()
        page.btn_credits = MagicMock()
        page.btn_credits.get_prev_sibling.return_value = None

        with patch.object(
            self.mod,
            "_",
            side_effect=lambda s: (
                "Mindestens 50 GiB erforderlich."
                if s == "Requires a disk of at least 50 GiB."
                else s
            ),
        ):
            page.retranslate()

        page.row_install.set_title.assert_called_once_with("Deploy AcmeOS")
        page.row_install.set_subtitle.assert_called_once_with(
            "Writes AcmeOS to disk. Mindestens 50 GiB erforderlich."
        )


if __name__ == "__main__":
    unittest.main()
