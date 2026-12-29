import json
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import MagicMock, patch

import gi
import pytest

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gio, GLib, Gtk  # noqa: E402

from bootc_shared.branding import COPY_DEFAULTS  # noqa: E402
from bootc_installer.views.done import BootcDone  # noqa: E402
from bootc_installer.windows import dialog_output  # noqa: E402
from bootc_installer.windows.dialog_credits import BootcCreditsWindow  # noqa: E402

# The installer bundles no credits of its own; a product supplies them
# through the branding layer. Bluefin's example package is the sample.
_BLUEFIN_ASSETS = (
    Path(__file__).resolve().parents[2]
    / "shared" / "branding" / "examples" / "bluefin" / "assets"
)
_CREDITS_JSON = _BLUEFIN_ASSETS / "credits.json"


def _pump():
    ctx = GLib.MainContext.default()
    while ctx.pending():
        ctx.iteration(False)


def _children(widget):
    child = widget.get_first_child()
    children = []
    while child is not None:
        children.append(child)
        child = child.get_next_sibling()
    return children


@pytest.fixture()
def host_window():
    window = Gtk.Window()
    window.present()
    _pump()
    yield window
    window.destroy()
    _pump()


def _make_done(window):
    controller = SimpleNamespace(
        # The store group needs both the URL and a QR asset: the installer
        # bundles no QR of its own any more, the branding layer supplies it.
        recipe={
            "distro_name": "Marlin",
            "store_url": "https://example.com",
            "store_qr_resource": str(_BLUEFIN_ASSETS / "store-qr.svg"),
        },
        close=MagicMock(),
        on_installation_confirmed=MagicMock(),
        retry_installation=MagicMock(),
    )
    widget = BootcDone(controller)
    window.set_child(widget)
    _pump()
    return widget, controller


class TestDoneScreen:
    def test_success_result_updates_header_and_store_visibility(self, host_window):
        done, controller = _make_done(host_window)
        controller.pretty_name = "Marlin DX"

        with patch.object(
            BootcDone, "_BootcDone__is_us_locale", return_value=True
        ):
            done.set_result(True, terminal=object(), elapsed_secs=125)

        assert done.page_header.title == "Marlin DX is installed"
        assert done.page_header.subtitle == (
            "Installed in 2:05. " + COPY_DEFAULTS["done_subtitle"]
        )
        assert done.btn_reboot.get_visible()
        assert not done.btn_close.get_visible()
        assert not done.btn_retry.get_visible()
        assert done.store_group.get_visible()

    def test_failure_result_shows_retry_controls_and_hint(self, host_window):
        done, _controller = _make_done(host_window)

        with patch.object(
            done,
            "_BootcDone__extract_failure_hint",
            return_value="Check your network and try again.",
        ):
            done.set_result(False, terminal=object())

        assert done.page_header.icon_name == "dialog-error-symbolic"
        assert done.page_header.title == "Installation failed"
        assert done.page_header.subtitle == "Check your network and try again."
        assert not done.btn_reboot.get_visible()
        assert done.btn_close.get_visible()
        assert done.btn_retry.get_visible()
        assert done.btn_log.has_css_class("suggested-action")

    def test_failure_result_uses_log_fallback_copy_when_hint_is_unavailable(
        self, host_window
    ):
        done, _controller = _make_done(host_window)

        with patch(
            "bootc_installer.views.progress._FISHERMAN_LOG_PATH",
            "/path/that/does/not/exist.log",
        ):
            done.set_result(False, terminal=object())

        assert (
            done.page_header.subtitle
            == "Check the log for details. Click 'Show Log' below."
        )
        assert done.btn_log.get_visible()
        assert done.btn_log.has_css_class("suggested-action")

    def test_retry_failure_then_success_resets_failure_only_controls(
        self, host_window
    ):
        done, controller = _make_done(host_window)
        controller.pretty_name = "Marlin DX"

        with patch.object(
            done,
            "_BootcDone__extract_failure_hint",
            return_value="Pull failed.",
        ):
            done.set_result(False, terminal=object())

        with patch.object(
            BootcDone, "_BootcDone__is_us_locale", return_value=False
        ):
            done.set_result(True, terminal=object(), elapsed_secs=9)

        assert done.page_header.icon_name == "object-select-symbolic"
        assert done.page_header.title == "Marlin DX is installed"
        assert done.page_header.subtitle == (
            "Installed in 0:09. " + COPY_DEFAULTS["done_subtitle"]
        )
        assert done.btn_reboot.get_visible()
        assert not done.btn_close.get_visible()
        assert not done.btn_retry.get_visible()
        assert not done.btn_log.has_css_class("suggested-action")
        assert not done.store_group.get_visible()

    def test_buttons_call_window_actions_and_show_log_dialog(self, host_window):
        done, controller = _make_done(host_window)

        with patch("bootc_installer.views.done.BootcDialogOutput") as dialog_cls:
            dialog = dialog_cls.return_value

            done.btn_retry.emit("clicked")
            done.btn_close.emit("clicked")
            done.btn_log.emit("clicked")
            _pump()

        # Try Again goes through the window's retry path, which shows the
        # progress page and refuses a second start; tests/ui/
        # test_install_flow.py drives that on the real window (#307).
        controller.retry_installation.assert_called_once_with()
        controller.on_installation_confirmed.assert_not_called()
        controller.close.assert_called_once_with()
        dialog_cls.assert_called_once_with(controller)
        dialog.present.assert_called_once_with(controller)


class TestLogDialog:
    """The real dialog: shared/progress/README.md, "Install log" (#457)."""

    def _open(self, host_window, path):
        with patch.object(dialog_output, "_LOG_PATH", str(path)):
            dialog = dialog_output.BootcDialogOutput(host_window)
        buf = dialog.log_view.get_buffer()
        assert str(path) in dialog.lbl_path.get_label()
        assert dialog.lbl_path.get_selectable()
        assert dialog.log_view.get_wrap_mode() == Gtk.WrapMode.WORD_CHAR
        return buf.get_text(buf.get_start_iter(), buf.get_end_iter(), False)

    def test_it_shows_the_path_and_only_the_current_run(self, host_window, tmp_path):
        log = tmp_path / "install.log"
        last = "=== install started: b ===\nnew\n"
        log.write_text("=== install started: a ===\nold\n" + last)
        assert self._open(host_window, log) == last

    def test_it_shows_the_path_when_there_is_no_log(self, host_window, tmp_path):
        assert self._open(host_window, tmp_path / "install.log") == "Log not available."

    def test_it_formats_ndjson_events_and_saves_redacted_log(self, host_window, tmp_path):
        log = tmp_path / "install.log"
        key = "mkta-rdcw-nnhu-fnbx"
        log.write_text(
            "=== install started: b ===\n"
            '{"type":"step","step":1,"total_steps":8,"step_name":"Partitioning disk"}\n'
            '{"type":"info","message":""}\n'
            f'{{"type":"recovery_key","key":"{key}"}}\n'
            f'{{"type":"telemetry","detail":"{key}"}}\n'
            '{"type":"error","message":"disk busy"}\n'
        )
        with patch.object(dialog_output, "_LOG_PATH", str(log)):
            dialog = dialog_output.BootcDialogOutput(host_window)
        buf = dialog.log_view.get_buffer()
        shown = buf.get_text(buf.get_start_iter(), buf.get_end_iter(), False)
        assert "[1/8] Partitioning disk" in shown
        assert "ERROR: disk busy" in shown
        assert "Recovery key: [redacted]" in shown
        assert '{"type":"telemetry","detail":"[redacted]"}' in shown
        assert key not in shown
        assert '"type":"step"' not in shown
        assert '"type":"info"' not in shown
        assert dialog.btn_save.get_visible()

        saved = tmp_path / "exported.log"
        mock_fd = MagicMock()
        with patch.object(dialog_output.Gtk, "FileDialog", return_value=mock_fd) as fd_cls:
            dialog.btn_save.emit("clicked")
            _pump()
        fd_cls.assert_called_once_with()
        mock_fd.save.assert_called_once()
        gfile = MagicMock()
        gfile.get_path.return_value = str(saved)
        mock_fd.save_finish.return_value = gfile
        dialog._BootcDialogOutput__on_save_finish(mock_fd, MagicMock())
        written = saved.read_text(encoding="utf-8")
        assert "[1/8] Partitioning disk" in written
        assert "ERROR: disk busy" in written
        assert '{"type":"telemetry","detail":"[redacted]"}' in written
        assert key not in written
        assert not dialog.save_banner.get_revealed()

    def test_it_redacts_repeated_key_from_window_when_event_already_redacted(self, host_window, tmp_path):
        log = tmp_path / "install.log"
        key = "mkta-rdcw-nnhu-fnbx"
        log.write_text(
            "=== install started: b ===\n"
            '{"type":"recovery_key","key":"[redacted]"}\n'
            f'{{"type":"telemetry","detail":"{key}"}}\n'
        )
        host_window.install_recovery_key = key
        with patch.object(dialog_output, "_LOG_PATH", str(log)):
            dialog = dialog_output.BootcDialogOutput(host_window)
        buf = dialog.log_view.get_buffer()
        shown = buf.get_text(buf.get_start_iter(), buf.get_end_iter(), False)
        assert '{"type":"telemetry","detail":"[redacted]"}' in shown
        assert key not in shown

    def test_save_failure_reveals_error_banner_until_next_save_succeeds(self, host_window, tmp_path):
        log = tmp_path / "install.log"
        log.write_text("=== install started: b ===\nline\n")
        with patch.object(dialog_output, "_LOG_PATH", str(log)):
            dialog = dialog_output.BootcDialogOutput(host_window)
        assert not dialog.save_banner.get_revealed()
        assert not dialog.save_banner.get_use_markup()

        amp_dir = tmp_path / "a&b"
        amp_dir.mkdir()
        mock_fd = MagicMock()
        bad_gfile = MagicMock()
        bad_gfile.get_path.return_value = str(amp_dir)  # directory -> IsADirectoryError
        mock_fd.save_finish.return_value = bad_gfile
        dialog._BootcDialogOutput__on_save_finish(mock_fd, MagicMock())
        assert dialog.save_banner.get_revealed()
        assert "Could not save log" in dialog.save_banner.get_title()
        assert "a&b" in dialog.save_banner.get_title()

        good_dest = tmp_path / "ok.log"
        good_gfile = MagicMock()
        good_gfile.get_path.return_value = str(good_dest)
        mock_fd.save_finish.return_value = good_gfile
        dialog._BootcDialogOutput__on_save_finish(mock_fd, MagicMock())
        assert not dialog.save_banner.get_revealed()
        assert good_dest.read_text(encoding="utf-8") == "=== install started: b ===\nline\n"

    def test_save_dialog_dismiss_is_silent_and_other_glib_error_shows_banner(self, host_window, tmp_path):
        log = tmp_path / "install.log"
        log.write_text("=== install started: b ===\nline\n")
        with patch.object(dialog_output, "_LOG_PATH", str(log)):
            dialog = dialog_output.BootcDialogOutput(host_window)

        mock_fd = MagicMock()
        for err in (
            GLib.Error.new_literal(Gtk.dialog_error_quark(), "Dismissed", Gtk.DialogError.DISMISSED),
            GLib.Error.new_literal(Gio.io_error_quark(), "Cancelled", Gio.IOErrorEnum.CANCELLED),
        ):
            mock_fd.save_finish.side_effect = err
            dialog._BootcDialogOutput__on_save_finish(mock_fd, MagicMock())
            assert not dialog.save_banner.get_revealed()

        mock_fd.save_finish.side_effect = GLib.Error.new_literal(
            Gtk.dialog_error_quark(),
            "Portal failure: /tmp/a&b.log",
            Gtk.DialogError.FAILED,
        )
        dialog._BootcDialogOutput__on_save_finish(mock_fd, MagicMock())
        assert dialog.save_banner.get_revealed()
        assert "Portal failure: /tmp/a&b.log" in dialog.save_banner.get_title()


class TestCreditsWindow:
    def test_populates_header_sections_and_cards(self, host_window):
        data = json.loads(_CREDITS_JSON.read_text())
        host_window.recipe = {"credits_data": str(_CREDITS_JSON)}
        credits = BootcCreditsWindow(host_window)

        assert credits.header_title.get_label() == data["header"]["title"]
        assert credits.header_subtitle.get_label() == data["header"]["subtitle"]
        assert credits.header_quote.get_label() == (
            f'{data["header"]["quote"]}\n— {data["header"]["quote_author"]}'
        )
        assert len(_children(credits.sections_box)) == len(data["sections"])

        first_section = _children(credits.sections_box)[0]
        section_box = first_section.get_child()
        section_children = _children(section_box)
        first_member = data["sections"][0]["members"][0]

        assert section_children[0].get_label() == data["sections"][0]["title"]
        assert section_children[1].get_label() == data["sections"][0]["subtitle"]

        flow_children = _children(section_children[2])
        assert len(flow_children) == len(data["sections"][0]["members"])

        first_card = flow_children[0].get_child().get_child()
        card_children = _children(first_card)
        info_labels = [
            child.get_label() for child in _children(card_children[1])
        ]

        assert card_children[0].get_label() == first_member["handle"][0].upper()
        assert info_labels == [
            first_member["handle"],
            first_member["title"],
            f'"{first_member["nickname"]}"',
        ]

        credits.force_close()
        _pump()

    def test_falls_back_when_credits_data_is_missing(self, host_window):
        class BrokenResourceFile:
            def load_contents(self, _cancellable):
                raise FileNotFoundError("missing resource")

        with patch(
            "bootc_installer.windows.dialog_credits.Gio.File.new_for_uri",
            return_value=BrokenResourceFile(),
        ), patch(
            "bootc_installer.windows.dialog_credits.os.path.exists",
            return_value=False,
        ), patch(
            "builtins.open",
            side_effect=FileNotFoundError("missing file"),
        ):
            credits = BootcCreditsWindow(host_window)

        assert credits.header_title.get_label() == "Credits"
        assert credits.header_subtitle.get_label() == "Data not available"
        assert len(_children(credits.sections_box)) == 0

        credits.force_close()
        _pump()
