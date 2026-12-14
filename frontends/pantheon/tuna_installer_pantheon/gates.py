"""Blocking gates and small dialogs, mirroring GNOME's windows/ layer.

GNOME blocks below-minimum machines before the wizard ever appears
(do_activate shows BootcRamWindow / BootcCpuWindow / BootcUnsupportedWindow
instead of BootcWindow) and confirms quitting mid-install (delete ->
AlertDialog "Exit Installer?" -> progress.terminate()). This frontend used
to warn inline on the welcome page and documented having no cancel UI at
all. These are the GTK4 + Granite 7 equivalents (Granite.MessageDialog and
Granite.Dialog, no window title, theme colors only; DESIGN.md):

- required_gate(): which gate, if any, fisherman's probe demands. Order
  mirrors GNOME's do_activate (RAM, CPU, then UEFI) and honors the same
  IGNORE_RAM / IGNORE_CPU escape hatches its Continue buttons relaunch
  with.
- RamGateWindow / CpuGateWindow: the requirement text plus Continue anyway
  (re-executes the installer with the matching IGNORE_* set, exactly what
  GNOME's __continue does with vanilla-installer) and Close.
- UnsupportedGateWindow: the UEFI text plus Power off (on the host --
  core.host_run crosses the Flatpak sandbox) and Close.
- PoweroffDialog: power off / restart / firmware-setup row, for the done
  page. The firmware row shows only on UEFI, as in dialog_poweroff.py.
- InstallLogDialog: the persistent install log (core.install_log_path())
  with a Copy button -- GNOME's dialog_output.py, whose LOG_PATH is the
  same per-install file core.open_install_log() appends to here.
- ConfirmExitDialog: "Exit Installer? Any progress will be lost." with
  Cancel / Exit, the delete-event guard for a running install.
- ConfirmCancelDialog: the question the progress page's Cancel button asks
  before it stops a disk write half-way (#299).
- CountdownEraseDialog: forced erase (insufficient free space, a foreign
  label) counts three seconds down before the erase button unlocks
  (gnome-setup's forced-erase dialog).
"""

import os
import sys

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Granite", "7.0")
from gi.repository import Gio, GLib, Granite, Gtk  # noqa: E402

from . import core, ui  # noqa: E402
from . import locale as locale_checks  # noqa: E402
from .i18n import _  # noqa: E402

__all__ = [
    "required_gate", "make_ram_gate", "make_cpu_gate", "make_unsupported_gate",
    "GATE_BUILDERS", "PoweroffDialog", "InstallLogDialog", "ConfirmExitDialog",
    "ConfirmCancelDialog", "CountdownEraseDialog", "run_dialog",
]


def run_dialog(dialog):
    """Present `dialog` and return its response id, like Gtk.Dialog.run().

    GTK4 has no run(). The pages ask a yes/no question and act on the
    answer in the same call, so this spins a nested main loop until the
    dialog responds or closes. The dialog is not destroyed: the caller does
    that, as it did after run().
    """
    loop = GLib.MainLoop()
    answer = []

    def on_response(_dialog, response):
        answer.append(response)
        loop.quit()

    def on_close(*_args):
        if not answer:
            answer.append(Gtk.ResponseType.DELETE_EVENT)
        loop.quit()
        return False

    dialog.connect("response", on_response)
    dialog.connect("close-request", on_close)
    dialog.present()
    loop.run()
    return answer[0]


class _Askable:
    """ask() for a dialog: present it, wait for the answer, return the response id."""

    def ask(self):
        return run_dialog(self)


def required_gate(unmet=None):
    """Which blocking gate the machine needs, or None.

    `unmet` is fisherman's system.unmet (core.unmet_requirements()); read
    live when omitted. RAM is checked before CPU before UEFI, the order
    GNOME's do_activate uses, and IGNORE_RAM / IGNORE_CPU skip their gate
    the way GNOME's Continue buttons relaunch with them set.
    """
    if unmet is None:
        unmet = core.unmet_requirements()
    items = set(unmet or [])
    if "ram" in items and os.environ.get("IGNORE_RAM") != "1":
        return "ram"
    if "cpu" in items and os.environ.get("IGNORE_CPU") != "1":
        return "cpu"
    if "uefi" in items:
        return "unsupported"
    return None


def _gate_window(title, body):
    """A small blocking window: a Granite.Placeholder with the requirement,
    and the action row under it."""
    win = Gtk.Window(title=_("{product} Installer").format(product=core.PRODUCT_NAME))
    win.set_default_size(480, 280)
    header = Gtk.HeaderBar()
    header.add_css_class("default-decoration")
    win.set_titlebar(header)
    box = ui.box(Gtk.Orientation.VERTICAL, ui.SPACING_SECTION, ui.MARGIN)
    win.set_child(box)
    win.gate_title = title
    win.gate_body = body
    box.append(ui.placeholder(title, GLib.markup_escape_text(body), "dialog-warning"))
    actions = Gtk.Box(spacing=ui.SPACING_ITEM)
    actions.set_halign(Gtk.Align.END)
    box.append(actions)
    win.gate_box = box
    return win, actions


def _relaunch_ignoring(var):
    """Re-execute this installer with IGNORE_RAM/IGNORE_CPU set: GNOME's
    Continue buttons relaunch with the matching variable; the gate then
    clears itself via required_gate()."""
    env = dict(os.environ, **{var: "1"})
    argv = [sys.executable] + sys.argv if sys.argv[0].endswith(".py") \
        else sys.argv
    try:
        os.execvpe(argv[0], argv, env)
    except OSError:
        pass


def _gate_body(key):
    lines = [core.BRANDING.text("requirements_title"),
             core.BRANDING.text(key)]
    return "\n\n".join(line for line in lines if line)


def _gate_body(key):
    lines = [core.BRANDING.text("requirements_title"),
             core.BRANDING.text(key)]
    return "\n\n".join(line for line in lines if line)


def make_ram_gate():
    """Below-minimum-memory gate (GNOME's BootcRamWindow)."""
    win, actions = _gate_window(_("Not enough memory"),
                                _gate_body("requirements_ram"))
    go = Gtk.Button(label=_("Continue anyway"))
    go.connect("clicked", lambda *_args: _relaunch_ignoring("IGNORE_RAM"))
    close = Gtk.Button(label=_("Close"))
    close.connect("clicked", lambda *_args: win.close())
    actions.append(close)
    actions.append(go)
    return win


def make_cpu_gate():
    """Below-minimum-CPU gate (GNOME's BootcCpuWindow)."""
    win, actions = _gate_window(_("Not enough processing power"),
                                _gate_body("requirements_cpu"))
    go = Gtk.Button(label=_("Continue anyway"))
    go.connect("clicked", lambda *_args: _relaunch_ignoring("IGNORE_CPU"))
    close = Gtk.Button(label=_("Close"))
    close.connect("clicked", lambda *_args: win.close())
    actions.append(close)
    actions.append(go)
    return win


def make_unsupported_gate():
    """No-UEFI gate (GNOME's BootcUnsupportedWindow): nothing to continue
    to, so the action is Power off."""
    win, actions = _gate_window(_("Unsupported firmware"),
                                _gate_body("requirements_uefi"))
    close = Gtk.Button(label=_("Close"))
    close.connect("clicked", lambda *_args: win.close())
    off = Gtk.Button(label=_("Power off"))
    off.add_css_class(ui.DESTRUCTIVE)
    off.connect("clicked",
                lambda *_args: core.host_run(["systemctl", "poweroff"]))
    actions.append(close)
    actions.append(off)
    return win


GATE_BUILDERS = {
    "ram": make_ram_gate,
    "cpu": make_cpu_gate,
    "unsupported": make_unsupported_gate,
}


def _dialog_box(dialog):
    """The content area of a Granite.Dialog, with Pantheon margins."""
    box = dialog.get_content_area()
    box.set_spacing(ui.SPACING_ITEM)
    ui.set_margin(box, ui.MARGIN)
    return box


class PoweroffDialog(_Askable, Granite.Dialog):
    """Power off / restart / firmware setup, for the done page.

    Mirrors dialog_poweroff.py: systemctl runs on the host (core.host_run
    crosses the Flatpak boundary), and the firmware row shows only on UEFI.
    """

    def __init__(self, parent):
        super().__init__(transient_for=parent, modal=True)
        self.set_default_size(360, 120)
        box = _dialog_box(self)
        self.row_poweroff = Gtk.Button(label=_("Power off"))
        self.row_reboot = Gtk.Button(label=_("Restart"))
        self.row_firmware_setup = Gtk.Button(label=_("Firmware setup"))
        self.row_poweroff.connect(
            "clicked", lambda *_args: core.host_run(["systemctl", "poweroff"]))
        self.row_reboot.connect(
            "clicked", lambda *_args: core.host_run(["systemctl", "reboot"]))
        self.row_firmware_setup.connect(
            "clicked", lambda *_args: core.host_run(
                ["systemctl", "reboot", "--firmware-setup"]))
        for row in (self.row_poweroff, self.row_reboot,
                    self.row_firmware_setup):
            box.append(row)
        # GNOME hides the firmware row off UEFI; local check, same rule.
        self.row_firmware_setup.set_visible(locale_checks.is_uefi())
        close = self.add_button(_("Close"), Gtk.ResponseType.CLOSE)
        self.set_default_response(Gtk.ResponseType.CLOSE)
        close.grab_focus()


class InstallLogDialog(_Askable, Granite.Dialog):
    """The persistent install log with a Copy button (dialog_output.py).

    The log is the file core.open_install_log() appends fisherman's output
    to during the install, so it survives the wizard process; here it is
    shown scrolled to the end, like GNOME's dialog.
    """

    def __init__(self, parent):
        super().__init__(transient_for=parent, modal=True)
        self.set_default_size(560, 360)
        box = _dialog_box(self)
        self.log_view = Gtk.TextView(editable=False, monospace=True)
        scroll = Gtk.ScrolledWindow(hexpand=True, vexpand=True)
        scroll.set_child(self.log_view)
        box.append(scroll)
        try:
            with open(core.install_log_path(), encoding="utf-8",
                      errors="replace") as fh:
                content = fh.read()
        except OSError:
            content = _("Log not available.")
        buf = self.log_view.get_buffer()
        buf.set_text(content or _("Log not available."))
        self.log_view.scroll_mark_onscreen(buf.get_insert())
        # Copy keeps the dialog open, so it is not a response button.
        row = Gtk.Box(spacing=ui.SPACING_ITEM)
        row.set_halign(Gtk.Align.END)
        self.btn_copy = Gtk.Button(label=_("Copy"))
        self.btn_copy.connect("clicked", self._on_copy)
        row.append(self.btn_copy)
        box.append(row)
        self.add_button(_("Close"), Gtk.ResponseType.CLOSE)
        self.set_default_response(Gtk.ResponseType.CLOSE)

    def _on_copy(self, _button):
        buf = self.log_view.get_buffer()
        start, end = buf.get_bounds()
        ui.clipboard().set(buf.get_text(start, end, False))
        self.btn_copy.set_label(_("Copied"))


class _AskDialog(_Askable, Granite.MessageDialog):
    """A Granite.MessageDialog for a yes/no question. The answer to give
    when nothing is chosen is Cancel; the affirmative button is last and
    never the default."""

    def __init__(self, parent, primary, secondary, icon_name="dialog-question",
                 badge_icon=None):
        super().__init__(
            primary_text=primary, secondary_text=secondary,
            image_icon=Gio.ThemedIcon.new(icon_name),
            buttons=Gtk.ButtonsType.NONE, modal=True, transient_for=parent)
        if badge_icon:
            self.set_property("badge_icon", Gio.ThemedIcon.new(badge_icon))
        # The secondary line, as a Gtk.Label the callers can read.
        self.body = self.get_property("secondary_label")


class ConfirmExitDialog(_AskDialog):
    """"Exit Installer? Any progress will be lost." -- the close-request
    guard while fisherman runs (GNOME's __on_exit_clicked AlertDialog)."""

    def __init__(self, parent):
        super().__init__(parent, _("Exit Installer?"),
                         _("Any progress will be lost."), "dialog-warning")
        self.cancel_btn = self.add_button(_("Cancel"), Gtk.ResponseType.CANCEL)
        self.exit_btn = self.add_button(_("Exit"), Gtk.ResponseType.OK)
        self.exit_btn.add_css_class(ui.DESTRUCTIVE)
        self.set_default_response(Gtk.ResponseType.CANCEL)


class ConfirmCancelDialog(_AskDialog):
    """"Cancel the installation?" -- asked before the progress page's Cancel
    button stops fisherman. A stray click must not stop a disk write
    half-way, so the safe answer is the default."""

    def __init__(self, parent, body_text=""):
        # body_text: during the copy of this computer's system the disk has
        # not changed yet, and the window passes progress_reuse_cancel (#267).
        super().__init__(
            parent, _("Cancel the installation?"),
            body_text or _("The installation stops and the disk is left "
                           "incomplete. You can start again afterwards."),
            "dialog-warning")
        self.keep_btn = self.add_button(_("Continue installing"),
                                        Gtk.ResponseType.CANCEL)
        self.stop_btn = self.add_button(_("Cancel installation"),
                                        Gtk.ResponseType.OK)
        self.stop_btn.add_css_class(ui.DESTRUCTIVE)
        self.set_default_response(Gtk.ResponseType.CANCEL)
        self.keep_btn.grab_focus()


class CountdownEraseDialog(_AskDialog):
    """"Erase the whole disk?" for a forced erase: the install has nowhere
    else to go (insufficient free space, a foreign disk label), so there is
    no free-space choice. The erase button counts three seconds down before
    it unlocks (gnome-setup's forced-erase dialog)."""

    COUNTDOWN_SECONDS = 3

    def __init__(self, parent, disk=""):
        super().__init__(
            parent, _("Erase the whole disk?"),
            _("Everything on {disk} will be erased, and this cannot be "
              "undone.").format(disk=disk or _("the selected disk")),
            "dialog-warning")
        self._left = self.COUNTDOWN_SECONDS
        self.back_btn = self.add_button(_("Back"), Gtk.ResponseType.CANCEL)
        self.erase_btn = self.add_button("", Gtk.ResponseType.OK)
        self.erase_btn.add_css_class(ui.DESTRUCTIVE)
        self.erase_btn.set_sensitive(False)
        self.set_default_response(Gtk.ResponseType.CANCEL)
        self._tick()

    def _tick(self):
        if self._left > 0:
            self.erase_btn.set_label(
                _("Erase everything ({left})").format(left=self._left))
            self._left -= 1
            GLib.timeout_add_seconds(1, self._tick_done)
        else:
            self.erase_btn.set_label(_("Erase everything"))
            self.erase_btn.set_sensitive(True)
        return False

    def _tick_done(self):
        # A destroyed dialog must not touch its buttons: the tick after the
        # answer belongs to nothing.
        try:
            self._tick()
        except RuntimeError:
            pass
        return False
