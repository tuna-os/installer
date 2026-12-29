import json
import logging
from gettext import gettext as _

from bootc_shared.progress import render_event
from bootc_shared.redact import LogRedactor, redact_recovery_key
from gi.repository import Adw, Gio, GLib, Gtk

from bootc_installer.utils.fisherman_runner import LOG_PATH as _LOG_PATH
from bootc_installer.utils.fisherman_session import (
    collect_recovery_keys,
    read_current_run,
    redact_with_keys,
)

logger = logging.getLogger("Installer::DialogOutput")


def _window_recovery_key(window) -> str:
    """Return a string recovery key held on `window`, or ""."""
    key = getattr(window, "install_recovery_key", "")
    return key.strip() if isinstance(key, str) else ""


def _is_silent_progress_event(line: str) -> bool:
    """Whether `line` is a silent info/substep progress event with no message."""
    if not line.startswith("{"):
        return False
    try:
        event = json.loads(line)
    except (json.JSONDecodeError, ValueError):
        return False
    return (
        isinstance(event, dict)
        and event.get("type") in ("info", "substep")
        and not event.get("message")
    )


def _is_save_cancelled(exc: BaseException) -> bool:
    """Whether `exc` means the user dismissed or cancelled the file chooser."""
    if not isinstance(exc, GLib.Error):
        return False
    return (
        exc.matches(Gtk.dialog_error_quark(), Gtk.DialogError.DISMISSED)
        or exc.matches(Gio.io_error_quark(), Gio.IOErrorEnum.CANCELLED)
    )


def format_log_for_display(content: str, known_key: str = "") -> str:
    """Format mixed NDJSON progress events and plain lines for human reading.

    Renders known protocol events with bootc_shared.progress.render_event,
    drops silent empty info/substep protocol events, preserves unknown JSON
    events and non-JSON output verbatim, and redacts any recovery keys.
    """
    if not content:
        return content
    keys = collect_recovery_keys(content, known_key)
    redactor = LogRedactor()
    formatted = []
    for raw_line in content.splitlines(keepends=True):
        safe_line = redact_with_keys(redactor.line(raw_line.rstrip("\r\n")), keys)
        ending = "\n" if raw_line.endswith("\n") else ""
        stripped = safe_line.strip()
        shown = render_event(stripped)
        if shown is None:
            if _is_silent_progress_event(stripped):
                continue
            formatted.append(safe_line + ending)
        else:
            out_line = redact_recovery_key(shown, redactor.known_key)
            formatted.append(redact_with_keys(out_line, keys) + ending)
    return "".join(formatted)


@Gtk.Template(resource_path="/org/bootcinstaller/Installer/gtk/dialog-output.ui")
class BootcDialogOutput(Adw.Dialog):
    __gtype_name__ = "BootcDialogOutput"
    __known_keys = ()

    log_view = Gtk.Template.Child()
    btn_copy = Gtk.Template.Child()
    btn_save = Gtk.Template.Child()
    save_banner = Gtk.Template.Child()
    lbl_path = Gtk.Template.Child()

    def __init__(self, window, **kwargs):
        super().__init__(**kwargs)
        self.set_title(_("Log"))
        self.btn_copy.set_tooltip_text(_("Copy All"))
        self.btn_save.set_label(_("Save Log"))
        self.btn_save.set_tooltip_text(_("Save Log"))
        self.__window = window
        window_key = _window_recovery_key(window)
        self.__known_keys = (window_key,) if window_key else ()

        # This run only, without the TPM recovery key: this text is what a
        # user copies into a bug report (#316). The file has the earlier runs.
        raw = read_current_run(_LOG_PATH, window_key)
        content = _("Log not available.") if raw is None else format_log_for_display(raw, window_key)

        # A user cannot guess the path in a Flatpak.
        self.lbl_path.set_label(_("Full log: {path}").format(path=_LOG_PATH))

        buf = self.log_view.get_buffer()
        buf.set_text(content)
        # Scroll to end so the last (most relevant) output is visible
        self.log_view.scroll_mark_onscreen(buf.get_insert())

        self.btn_copy.connect("clicked", self.__on_copy)
        self.btn_save.connect("clicked", self.__on_save)

    def _current_log_text(self) -> str:
        buf = self.log_view.get_buffer()
        start, end = buf.get_bounds()
        return redact_with_keys(buf.get_text(start, end, False), self.__known_keys)

    def __on_copy(self, button):
        self.get_clipboard().set(self._current_log_text())
        self.btn_copy.set_icon_name("object-select-symbolic")

    def __on_save(self, button):
        dialog = Gtk.FileDialog()
        dialog.set_title(_("Save Log"))
        dialog.set_initial_name("install.log")
        root = self.get_root()
        if isinstance(root, Gtk.Window):
            parent = root
        elif isinstance(self.__window, Gtk.Window):
            parent = self.__window
        else:
            parent = None
        dialog.save(parent, None, self.__on_save_finish)

    def __on_save_finish(self, file_dialog, result):
        try:
            gfile = file_dialog.save_finish(result)
        except Exception as exc:
            if _is_save_cancelled(exc):
                logger.debug("Save log dialog did not complete: %s", exc)
                return
            self._show_save_error(exc)
            return
        if gfile is None:
            return
        self._write_log_file(gfile)

    def _show_save_error(self, exc: BaseException):
        logger.warning("Failed to save install log: %s", exc)
        raw_detail = (
            exc.message
            if isinstance(exc, GLib.Error) and getattr(exc, "message", "")
            else str(exc)
        )
        detail = " ".join(str(raw_detail).split()) or type(exc).__name__
        self.save_banner.set_title(_("Could not save log: {error}").format(error=detail))
        self.save_banner.set_revealed(True)

    def _write_log_file(self, gfile):
        self.save_banner.set_revealed(False)
        text = self._current_log_text()
        path = gfile.get_path() if hasattr(gfile, "get_path") else None
        try:
            if path:
                with open(path, "w", encoding="utf-8") as fh:
                    fh.write(text)
            else:
                result = gfile.replace_contents(
                    text.encode("utf-8"),
                    None,
                    False,
                    Gio.FileCreateFlags.REPLACE_DESTINATION,
                    None,
                )
                if result is False or (isinstance(result, tuple) and result and result[0] is False):
                    raise OSError(_("Write did not complete"))
        except Exception as exc:
            self._show_save_error(exc)
