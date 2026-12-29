"""Unit tests for windows/dialog*.py and windows/window_*.py.

No display required — GTK is stubbed and classes are instantiated via
__new__ plus manual attribute injection.
"""

import os
import pathlib
import re
import sys
import tempfile
import types
import unittest
from unittest.mock import MagicMock, patch

from bootc_shared.branding import COPY_DEFAULTS


def _build_gi_stubs():
    gi_mod = types.ModuleType("gi")
    repo_mod = types.ModuleType("gi.repository")

    class _Template:
        def __call__(self, *args, **kwargs):
            return lambda cls: cls

        def Child(self, *args, **kwargs):
            return MagicMock()

    class _StubBase:
        def __init__(self, *args, **kwargs):
            pass

        def __getattr__(self, name):
            return lambda *args, **kwargs: None

    class _FakeGError(Exception):
        def __init__(self, message="", domain="", code=0):
            super().__init__(message)
            self.message = message
            self.domain = domain
            self.code = code

        def matches(self, domain, code):
            return self.domain == domain and self.code == code

    gtk_mod = types.ModuleType("gi.repository.Gtk")
    gtk_mod.Template = _Template()
    gtk_mod.Box = _StubBase
    gtk_mod.Window = _StubBase
    gtk_mod.FileDialog = MagicMock()
    gtk_mod.DialogError = types.SimpleNamespace(FAILED=0, DISMISSED=1)
    gtk_mod.dialog_error_quark = lambda: "gtk-dialog-error-quark"

    adw_mod = types.ModuleType("gi.repository.Adw")
    adw_mod.Window = _StubBase
    adw_mod.Dialog = _StubBase
    adw_mod.AlertDialog = _StubBase
    adw_mod.Bin = _StubBase

    gobject_mod = types.ModuleType("gi.repository.GObject")
    gobject_mod.Property = lambda *a, **kw: (lambda f: property(f))
    gobject_mod.SignalFlags = types.SimpleNamespace(RUN_FIRST=0)

    gio_mod = types.ModuleType("gi.repository.Gio")
    gio_mod.FileCreateFlags = types.SimpleNamespace(REPLACE_DESTINATION=0)
    gio_mod.IOErrorEnum = types.SimpleNamespace(FAILED=0, PERMISSION_DENIED=14, CANCELLED=19)
    gio_mod.io_error_quark = lambda: "g-io-error-quark"
    glib_mod = MagicMock()
    glib_mod.Error = _FakeGError

    for name, mod in [
        ("Gtk", gtk_mod),
        ("Adw", adw_mod),
        ("GObject", gobject_mod),
        ("Gio", gio_mod),
        ("GLib", glib_mod),
    ]:
        setattr(repo_mod, name, mod)
        sys.modules[f"gi.repository.{name}"] = mod

    gi_mod.repository = repo_mod
    gi_mod.require_version = lambda *a, **kw: None
    sys.modules["gi"] = gi_mod
    sys.modules["gi.repository"] = repo_mod


def _import_window_modules():
    """Import window/dialog modules with gi + bootc_installer stubs active.

    Uses the save-and-restore pattern so that permanent entries in sys.modules
    (e.g. bootc_installer.core.system used by test_system.py) are not polluted
    after this function returns.
    """
    managed = [
        "gi",
        "gi.repository",
        "gi.repository.Gtk",
        "gi.repository.Adw",
        "gi.repository.GObject",
        "gi.repository.Gio",
        "gi.repository.GLib",
        "bootc_installer.core.system",
        "bootc_installer.utils.recipe",
    ]
    originals = {name: sys.modules.get(name) for name in managed}

    _build_gi_stubs()

    # Stub core.system so dialog_poweroff's module-level
    # `from bootc_installer.core.system import Systeminfo` succeeds.
    _core_mod = types.ModuleType("bootc_installer.core.system")

    class _Systeminfo:
        @staticmethod
        def is_uefi():
            return True

    _core_mod.Systeminfo = _Systeminfo
    sys.modules["bootc_installer.core.system"] = _core_mod

    # Stub recipe so window_cpu/ram/unsupported __init__ can call RecipeLoader().
    _recipe = types.ModuleType("bootc_installer.utils.recipe")
    _recipe.RecipeLoader = MagicMock(
        return_value=MagicMock(raw={"distro_name": "TestOS"})
    )
    sys.modules["bootc_installer.utils.recipe"] = _recipe

    # Clear any previously cached versions of the modules under test so
    # they are re-imported under the active stubs.
    for mod_name in [
        "bootc_installer.windows.dialog",
        "bootc_installer.windows.dialog_output",
        "bootc_installer.windows.dialog_poweroff",
        "bootc_installer.windows.requirements",
        "bootc_installer.windows.window_cpu",
        "bootc_installer.windows.window_ram",
        "bootc_installer.windows.window_unsupported",
    ]:
        sys.modules.pop(mod_name, None)

    try:
        import importlib
        dialog_mod = importlib.import_module("bootc_installer.windows.dialog")
        dialog_output_mod = importlib.import_module("bootc_installer.windows.dialog_output")
        dialog_poweroff_mod = importlib.import_module("bootc_installer.windows.dialog_poweroff")
        window_cpu_mod = importlib.import_module("bootc_installer.windows.window_cpu")
        window_ram_mod = importlib.import_module("bootc_installer.windows.window_ram")
        window_unsupported_mod = importlib.import_module("bootc_installer.windows.window_unsupported")
        return (
            dialog_mod.BootcDialog,
            dialog_output_mod.BootcDialogOutput,
            dialog_output_mod._LOG_PATH,
            dialog_poweroff_mod.BootcPoweroffDialog,
            window_cpu_mod.BootcCpuWindow,
            window_ram_mod.BootcRamWindow,
            window_unsupported_mod.BootcUnsupportedWindow,
            # Return module objects so tests can use patch.object directly,
            # surviving test_main_args.py tearDownClass() which pops these
            # modules from sys.modules between test classes.
            window_cpu_mod,
            window_ram_mod,
            dialog_output_mod,
        )
    finally:
        # Restore originals so other test files see the real modules.
        for name, original in originals.items():
            if original is None:
                sys.modules.pop(name, None)
            else:
                sys.modules[name] = original


(
    BootcDialog,
    BootcDialogOutput,
    _LOG_PATH,
    BootcPoweroffDialog,
    BootcCpuWindow,
    BootcRamWindow,
    BootcUnsupportedWindow,
    _window_cpu_mod,
    _window_ram_mod,
    _dialog_output_mod,
) = _import_window_modules()


class TestLogPath(unittest.TestCase):
    def test_is_absolute_path(self):
        self.assertTrue(os.path.isabs(_LOG_PATH))

    def test_is_the_shared_install_log(self):
        self.assertTrue(_LOG_PATH.endswith("/tuna-installer/install.log"))


class TestBootcDialog(unittest.TestCase):
    def test_gtype_name(self):
        self.assertEqual(BootcDialog.__gtype_name__, "BootcDialog")

    def test_init_sets_title_text_and_close_response(self):
        obj = BootcDialog.__new__(BootcDialog)
        obj.add_response = MagicMock()
        obj.set_default_response = MagicMock()
        obj.set_close_response = MagicMock()
        # Adw.AlertDialog is a MagicMock stub here: only the responses are
        # ours to check.
        with patch.object(type(obj).__mro__[1], "__init__", return_value=None) as base:
            BootcDialog.__init__(obj, MagicMock(), "Alert Title", "Alert body text")
        base.assert_called_once_with(heading="Alert Title", body="Alert body text")
        obj.add_response.assert_called_once()
        obj.set_close_response.assert_called_once_with("close")


class TestDialogOutputInit(unittest.TestCase):
    def _make_base(self):
        obj = BootcDialogOutput.__new__(BootcDialogOutput)
        obj.log_view = MagicMock()
        obj.btn_copy = MagicMock()
        obj.btn_save = MagicMock()
        obj.save_banner = MagicMock()
        obj.lbl_path = MagicMock()
        buf = MagicMock()
        obj.log_view.get_buffer.return_value = buf
        return obj, buf

    def _init(self, content, window=None):
        """Open the dialog on a temporary log; None for no log."""
        obj, buf = self._make_base()
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "install.log")
            if content is not None:
                with open(path, "w", encoding="utf-8") as fh:
                    fh.write(content)
            with patch.dict(BootcDialogOutput.__init__.__globals__, {"_LOG_PATH": path}):
                BootcDialogOutput.__init__(obj, MagicMock() if window is None else window)
        # Shown with and without a log (shared/progress/README.md, "Show the path").
        self.assertIn(path, obj.lbl_path.set_label.call_args[0][0])
        return buf.set_text.call_args[0][0]

    def test_init_shows_the_log_and_its_path(self):
        self.assertEqual(self._init("log content here"), "log content here")

    def test_init_shows_only_the_current_run(self):
        last = "=== install started: b ===\nnew\n"
        self.assertEqual(self._init("=== install started: a ===\nold\n" + last), last)

    def test_init_uses_fallback_when_no_log(self):
        self.assertIn("not available", self._init(None).lower())

    def test_init_formats_ndjson_events_and_redacts_recovery_key(self):
        raw = (
            "=== install started: b ===\n"
            '{"type":"step","step":1,"total_steps":8,"step_name":"Partitioning disk"}\n'
            '{"type":"substep","message":"Creating GPT table"}\n'
            '{"type":"info","message":""}\n'
            '{"type":"recovery_key","key":"secret-recovery-1234"}\n'
            '{"type":"telemetry","detail":"secret-recovery-1234"}\n'
            "stderr: secret-recovery-1234 leaked\n"
            '{"type":"error","message":"disk busy"}\n'
        )
        shown = self._init(raw)
        self.assertIn("[1/8] Partitioning disk", shown)
        self.assertIn("  Creating GPT table", shown)
        self.assertIn("Recovery key: [redacted]", shown)
        self.assertIn('{"type":"telemetry","detail":"[redacted]"}', shown)
        self.assertIn("stderr: [redacted] leaked", shown)
        self.assertIn("ERROR: disk busy", shown)
        self.assertNotIn("secret-recovery-1234", shown)
        self.assertNotIn('"type":"step"', shown)
        self.assertNotIn('"type":"info"', shown)

    def test_init_redacts_repeated_key_using_window_recovery_key_when_event_already_redacted(self):
        key = "mkta-rdcw-nnhu-fnbx"
        raw = (
            "=== install started: b ===\n"
            '{"type":"recovery_key","key":"[redacted]"}\n'
            f'{{"type":"telemetry","detail":"{key}"}}\n'
        )
        win = types.SimpleNamespace(install_recovery_key=key)
        shown = self._init(raw, window=win)
        self.assertIn('{"type":"telemetry","detail":"[redacted]"}', shown)
        self.assertNotIn(key, shown)

    def test_format_log_for_display_redacts_repeated_recovery_key(self):
        raw = (
            "before: secret-recovery-1234\n"
            '{"type":"recovery_key","key":"secret-recovery-1234"}\n'
            "stderr: secret-recovery-1234 leaked\n"
        )
        formatted = _dialog_output_mod.format_log_for_display(raw)
        self.assertEqual(
            formatted,
            "before: [redacted]\nRecovery key: [redacted]\nstderr: [redacted] leaked\n",
        )

    def test_format_log_for_display_keeps_unknown_event_types_and_drops_empty_silent_events(self):
        raw = (
            '{"type":"info","message":""}\n'
            '{"type":"substep","message":""}\n'
            '{"type":"substep"}\n'
            '{"type":"recovery_key","key":"secret-recovery-1234"}\n'
            '{"type":"telemetry","detail":"secret-recovery-1234","ok":true}\n'
            '{"type":"future_event","count":42}\n'
        )
        formatted = _dialog_output_mod.format_log_for_display(raw)
        self.assertEqual(
            formatted,
            "Recovery key: [redacted]\n"
            '{"type":"telemetry","detail":"[redacted]","ok":true}\n'
            '{"type":"future_event","count":42}\n',
        )

    def test_save_banner_disables_pango_markup_in_blueprint(self):
        blp_path = (
            pathlib.Path(__file__).resolve().parents[2]
            / "bootc_installer"
            / "gtk"
            / "dialog-output.blp"
        )
        text = blp_path.read_text(encoding="utf-8")
        match = re.search(r"Adw\.Banner\s+save_banner\s*\{(.*?)\}", text, re.DOTALL)
        self.assertIsNotNone(match)
        self.assertRegex(match.group(1), r"\buse-markup:\s*false\s*;")


class TestDialogOutputSave(unittest.TestCase):
    def _make_obj(self, buffer_text="formatted log"):
        obj = BootcDialogOutput.__new__(BootcDialogOutput)
        obj._BootcDialogOutput__window = MagicMock()
        obj.log_view = MagicMock()
        obj.btn_copy = MagicMock()
        obj.btn_save = MagicMock()
        obj.save_banner = MagicMock()
        buf = MagicMock()
        buf.get_bounds.return_value = (MagicMock(), MagicMock())
        buf.get_text.return_value = buffer_text
        obj.log_view.get_buffer.return_value = buf
        obj.get_root = MagicMock(return_value=None)
        return obj

    def test_on_save_opens_file_dialog_with_default_filename(self):
        obj = self._make_obj()
        mock_dialog = MagicMock()
        with patch.object(_dialog_output_mod.Gtk, "FileDialog", return_value=mock_dialog) as fd_cls:
            obj._BootcDialogOutput__on_save(None)
        fd_cls.assert_called_once_with()
        mock_dialog.set_initial_name.assert_called_once_with("install.log")
        mock_dialog.save.assert_called_once()

    def test_save_finish_writes_redacted_log_to_selected_path(self):
        key = "mkta-rdcw-nnhu-fnbx"
        obj = self._make_obj(f"[1/8] Step\nRecovery key: {key}\nERROR: boom\n")
        with tempfile.TemporaryDirectory() as tmp:
            dest = os.path.join(tmp, "saved.log")
            gfile = MagicMock()
            gfile.get_path.return_value = dest
            file_dialog = MagicMock()
            file_dialog.save_finish.return_value = gfile
            obj._BootcDialogOutput__on_save_finish(file_dialog, MagicMock())
            with open(dest, encoding="utf-8") as fh:
                written = fh.read()
        self.assertIn("[1/8] Step", written)
        self.assertIn("Recovery key: [redacted]", written)
        self.assertIn("ERROR: boom", written)
        self.assertNotIn(key, written)

    def test_save_finish_ignores_cancelled_dialog(self):
        glib_err = _dialog_output_mod.GLib.Error
        cases = [
            glib_err(
                "Dismissed",
                _dialog_output_mod.Gtk.dialog_error_quark(),
                _dialog_output_mod.Gtk.DialogError.DISMISSED,
            ),
            glib_err(
                "Cancelled",
                _dialog_output_mod.Gio.io_error_quark(),
                _dialog_output_mod.Gio.IOErrorEnum.CANCELLED,
            ),
        ]
        for exc in cases:
            with self.subTest(domain=exc.domain, code=exc.code):
                obj = self._make_obj()
                file_dialog = MagicMock()
                file_dialog.save_finish.side_effect = exc
                obj._BootcDialogOutput__on_save_finish(file_dialog, MagicMock())
                file_dialog.save_finish.assert_called_once()
                obj.save_banner.set_revealed.assert_not_called()

    def test_save_finish_shows_banner_on_non_dismiss_error(self):
        glib_err = _dialog_output_mod.GLib.Error
        obj = self._make_obj()
        file_dialog = MagicMock()
        file_dialog.save_finish.side_effect = glib_err(
            "Portal failure for '/tmp/a&b.log'",
            _dialog_output_mod.Gtk.dialog_error_quark(),
            _dialog_output_mod.Gtk.DialogError.FAILED,
        )
        obj._BootcDialogOutput__on_save_finish(file_dialog, MagicMock())
        obj.save_banner.set_title.assert_called_once()
        title = obj.save_banner.set_title.call_args[0][0]
        self.assertIn("Could not save log", title)
        self.assertIn("Portal failure for '/tmp/a&b.log'", title)
        obj.save_banner.set_revealed.assert_called_once_with(True)

    def test_save_finish_shows_feedback_when_path_with_ampersand_write_fails(self):
        obj = self._make_obj("log text")
        with tempfile.TemporaryDirectory() as tmp:
            bad_dir = os.path.join(tmp, "a&b<c")
            os.mkdir(bad_dir)
            gfile = MagicMock()
            gfile.get_path.return_value = bad_dir
            file_dialog = MagicMock()
            file_dialog.save_finish.return_value = gfile
            obj._BootcDialogOutput__on_save_finish(file_dialog, MagicMock())
        obj.save_banner.set_title.assert_called_once()
        title = obj.save_banner.set_title.call_args[0][0]
        self.assertIn("Could not save log", title)
        self.assertIn("a&b<c", title)
        obj.save_banner.set_revealed.assert_any_call(True)

    def test_save_finish_shows_feedback_when_path_write_fails(self):
        obj = self._make_obj("log text")
        with tempfile.TemporaryDirectory() as tmp:
            gfile = MagicMock()
            # Writing to a directory path raises IsADirectoryError
            gfile.get_path.return_value = tmp
            file_dialog = MagicMock()
            file_dialog.save_finish.return_value = gfile
            obj._BootcDialogOutput__on_save_finish(file_dialog, MagicMock())
        obj.save_banner.set_title.assert_called_once()
        self.assertIn("Could not save log", obj.save_banner.set_title.call_args[0][0])
        obj.save_banner.set_revealed.assert_any_call(True)

    def test_save_finish_shows_feedback_when_gfile_write_fails(self):
        obj = self._make_obj("log text")
        gfile = MagicMock()
        gfile.get_path.return_value = None
        gfile.replace_contents.side_effect = PermissionError("read-only target")
        file_dialog = MagicMock()
        file_dialog.save_finish.return_value = gfile
        obj._BootcDialogOutput__on_save_finish(file_dialog, MagicMock())
        obj.save_banner.set_title.assert_called_once()
        self.assertIn("read-only target", obj.save_banner.set_title.call_args[0][0])
        obj.save_banner.set_revealed.assert_any_call(True)

    def test_save_finish_hides_banner_on_subsequent_success(self):
        obj = self._make_obj("log text")
        with tempfile.TemporaryDirectory() as tmp:
            dest = os.path.join(tmp, "ok.log")
            gfile = MagicMock()
            gfile.get_path.return_value = dest
            file_dialog = MagicMock()
            file_dialog.save_finish.return_value = gfile
            obj._BootcDialogOutput__on_save_finish(file_dialog, MagicMock())
        obj.save_banner.set_revealed.assert_called_once_with(False)
        obj.save_banner.set_title.assert_not_called()


class TestDialogOutputCopy(unittest.TestCase):
    def _make_obj(self):
        obj = BootcDialogOutput.__new__(BootcDialogOutput)
        obj.log_view = MagicMock()
        obj.btn_copy = MagicMock()
        buf = MagicMock()
        start, end = MagicMock(), MagicMock()
        buf.get_bounds.return_value = (start, end)
        buf.get_text.return_value = "copied log text"
        obj.log_view.get_buffer.return_value = buf
        clipboard = MagicMock()
        obj.get_clipboard = MagicMock(return_value=clipboard)
        return obj, clipboard

    def test_on_copy_writes_text_to_clipboard(self):
        obj, clipboard = self._make_obj()
        obj._BootcDialogOutput__on_copy(None)
        clipboard.set.assert_called_once_with("copied log text")

    def test_on_copy_sets_ok_icon(self):
        obj, _ = self._make_obj()
        obj._BootcDialogOutput__on_copy(None)
        obj.btn_copy.set_icon_name.assert_called_once_with("object-select-symbolic")


class TestDialogPoweroffInit(unittest.TestCase):
    def test_init_connects_signals(self):
        obj = BootcPoweroffDialog.__new__(BootcPoweroffDialog)
        obj.row_poweroff = MagicMock()
        obj.row_reboot = MagicMock()
        obj.row_firmware_setup = MagicMock()
        BootcPoweroffDialog.__init__(obj, MagicMock())
        obj.row_poweroff.connect.assert_called_once()
        obj.row_reboot.connect.assert_called_once()
        obj.row_firmware_setup.connect.assert_called_once()

    def test_init_shows_firmware_setup_when_uefi(self):
        obj = BootcPoweroffDialog.__new__(BootcPoweroffDialog)
        obj.row_poweroff = MagicMock()
        obj.row_reboot = MagicMock()
        obj.row_firmware_setup = MagicMock()
        BootcPoweroffDialog.__init__(obj, MagicMock())
        # _Systeminfo.is_uefi() returns True
        obj.row_firmware_setup.set_visible.assert_called_once_with(True)


def _host_actions_executor(answer):
    """A recording executor behind bootc_installer.utils.host_actions."""
    from tests.unit.fake_host import FakeExecutor
    ex = FakeExecutor([answer], in_flatpak=False)
    return ex, patch("bootc_installer.utils.host_actions.default_executor", return_value=ex)


class TestDialogPoweroffActions(unittest.TestCase):
    def setUp(self):
        self.obj = BootcPoweroffDialog.__new__(BootcPoweroffDialog)

    def _ran(self, handler):
        from bootc_installer.utils.host import Scope
        from tests.unit.fake_host import OK
        ex, patcher = _host_actions_executor(OK)
        with patcher:
            handler(None)
        self.assertIs(ex.calls[0][2], Scope.HOST)
        return ex.calls[0][4]

    def test_on_poweroff_calls_systemctl_poweroff(self):
        self.assertEqual(self._ran(self.obj._BootcPoweroffDialog__on_poweroff),
                         ["systemctl", "poweroff"])

    def test_on_reboot_calls_systemctl_reboot(self):
        self.assertEqual(self._ran(self.obj._BootcPoweroffDialog__on_reboot),
                         ["systemctl", "reboot"])

    def test_on_firmware_setup_calls_systemctl_reboot_firmware(self):
        self.assertEqual(self._ran(self.obj._BootcPoweroffDialog__on_firmware_setup),
                         ["systemctl", "reboot", "--firmware-setup"])


class TestWindowCpu(unittest.TestCase):
    def test_init_sets_description_label(self):
        obj = BootcCpuWindow.__new__(BootcCpuWindow)
        obj.description_label = MagicMock()
        obj.btn_continue = MagicMock()
        BootcCpuWindow.__init__(obj)
        obj.description_label.set_label.assert_called_once()
        label = obj.description_label.set_label.call_args[0][0]
        # fisherman's unmet requirement, in the shared copy every frontend
        # shows (shared/probe/README.md).
        self.assertEqual(label.splitlines(), [COPY_DEFAULTS["requirements_title"],
                                              COPY_DEFAULTS["requirements_cpu"]])

    def test_continue_spawns_process_and_exits(self):
        from tests.unit.fake_host import STARTED
        obj = BootcCpuWindow.__new__(BootcCpuWindow)
        ex, patcher = _host_actions_executor(STARTED)
        with patcher, patch.object(_window_cpu_mod.sys, "exit") as mock_exit:
            obj._BootcCpuWindow__continue(None)
            mock_exit.assert_called_once_with(0)
        self.assertEqual([(c[0], c[4]) for c in ex.calls], [("spawn", ["env", "IGNORE_RAM=1", "IGNORE_CPU=1", "vanilla-installer"])])


class TestWindowRam(unittest.TestCase):
    def test_init_sets_description_label(self):
        obj = BootcRamWindow.__new__(BootcRamWindow)
        obj.description_label = MagicMock()
        obj.btn_continue = MagicMock()
        BootcRamWindow.__init__(obj)
        obj.description_label.set_label.assert_called_once()
        label = obj.description_label.set_label.call_args[0][0]
        # fisherman's unmet requirement, in the shared copy every frontend
        # shows (shared/probe/README.md).
        self.assertEqual(label.splitlines(), [COPY_DEFAULTS["requirements_title"],
                                              COPY_DEFAULTS["requirements_ram"]])

    def test_continue_spawns_process_and_exits(self):
        from tests.unit.fake_host import STARTED
        obj = BootcRamWindow.__new__(BootcRamWindow)
        ex, patcher = _host_actions_executor(STARTED)
        with patcher, patch.object(_window_ram_mod.sys, "exit") as mock_exit:
            obj._BootcRamWindow__continue(None)
            mock_exit.assert_called_once_with(0)
        self.assertEqual([(c[0], c[4]) for c in ex.calls], [("spawn", ["env", "IGNORE_RAM=1", "vanilla-installer"])])


class TestWindowUnsupported(unittest.TestCase):
    def test_init_sets_description_label(self):
        obj = BootcUnsupportedWindow.__new__(BootcUnsupportedWindow)
        obj.description_label = MagicMock()
        obj.btn_poweroff = MagicMock()
        BootcUnsupportedWindow.__init__(obj)
        obj.description_label.set_label.assert_called_once()
        label = obj.description_label.set_label.call_args[0][0]
        # fisherman's unmet requirement, in the shared copy every frontend
        # shows (shared/probe/README.md).
        self.assertEqual(label.splitlines(), [COPY_DEFAULTS["requirements_title"],
                                              COPY_DEFAULTS["requirements_uefi"]])

    def test_on_poweroff_calls_systemctl(self):
        from bootc_installer.utils.host import Scope
        from tests.unit.fake_host import OK
        obj = BootcUnsupportedWindow.__new__(BootcUnsupportedWindow)
        ex, patcher = _host_actions_executor(OK)
        with patcher:
            obj._BootcUnsupportedWindow__on_poweroff(None)
        # On the host now, as the poweroff dialog: a Flatpak has no systemctl.
        self.assertEqual(ex.calls[0][4], ["systemctl", "poweroff"])
        self.assertIs(ex.calls[0][2], Scope.HOST)


if __name__ == "__main__":
    unittest.main()
