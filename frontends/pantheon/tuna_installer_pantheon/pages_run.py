"""The pages from the install to the end: progress, recovery key, handoff and
done. GTK4 + Granite 7 (see ui.py); the logic is that of the XFCE frontend's
pages, which the tests hold it to."""

import sys

from bootc_shared import completion, redact
from bootc_shared import progress as progress_parser

from . import core, gates, ui
from . import daemon as daemon_client
from .i18n import _
from .logo import product_logo
from .pages_base import Page, a11y_name, problem_label, show_problem

Gio, Gtk = ui.Gio, ui.Gtk

PAGE_ORDER = ["welcome", "language", "keyboard", "timezone", "network",
              "prerelease", "eula", "source", "rst", "destination", "wipe",
              "setup", "identity", "confirm", "progress", "recovery",
              "handoff", "done"]

__all__ = [
    "PAGE_ORDER", "progress_parser_event", "readable_log", "failure_reason",
    "ProgressPage", "RecoveryKeyDialog", "qr_available", "RecoveryPage",
    "HandoffPage", "DonePage",
]


def progress_parser_event(line):
    """Whether `line` is an event of fisherman's progress protocol."""
    import json
    try:
        event = json.loads(line)
    except ValueError:
        return False
    return isinstance(event, dict) and bool(event.get("type"))


def readable_log(text):
    """The install log for a person: each protocol line as its sentence."""
    lines = []
    for line in text.splitlines():
        shown = progress_parser.render_event(line)
        if shown is None and progress_parser_event(line):
            continue
        lines.append(line if shown is None else shown)
    return "\n".join(lines)


def failure_reason(error):
    """fisherman's message as a sentence, "" when it sent none."""
    message = ((error or {}).get("message") or "").strip()
    if not message:
        return ""
    message = message[0].upper() + message[1:]
    return message if message[-1] in ".!?…" else message + "."


class ProgressPage(Page):
    title = core.BRANDING.text("progress_title")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Installing"))
        self.a11y_label = _("Installing")  # GTK4 cannot read a name back (app._show_step)
        self.steplabel = Gtk.Label(xalign=0)
        self.append(self.steplabel)
        self.bar = Gtk.ProgressBar(show_text=True)
        a11y_name(self.bar, _("Installation progress"))
        self.append(self.bar)
        # progress_note ("Do not power off the computer.") -- the one warning
        # that matters while the disk is being written. Empty hides it.
        self.note = Gtk.Label(label=core.BRANDING.text("progress_note"),
                              xalign=0, wrap=True)
        self.note.add_css_class(ui.DIM)
        self.note.set_visible(bool(self.note.get_text()))
        self.append(self.note)
        # The copy of this computer's system before the first step (#267):
        # fisherman's source_reuse events. Hidden on every other install.
        self.reuselabel = Gtk.Label(xalign=0, selectable=True, wrap=True)
        self.reuselabel.add_css_class(ui.DIM)
        self.reuselabel.set_visible(False)
        self.append(self.reuselabel)
        # Multi-line parser context (current step, weight, seen substeps).
        self._progress = progress_parser.new_progress_state()
        # The one step label that names the product ("Installing {product}…")
        # must say what this build installs, not a hardcoded distro.
        progress_parser.set_product_name(core.PRODUCT_NAME)
        progress_parser.set_install_label(core.BRANDING.text("progress_title"))
        # fisherman names each step with a stable step_id; its label is the
        # copy key "step_<id>".
        progress_parser.set_step_label_resolver(
            lambda step_id: core.BRANDING.text("step_" + step_id))
        # The log is visible by default: a person installing an OS wants the
        # output.
        self.logview = Gtk.TextView(editable=False, monospace=True)
        a11y_name(self.logview, _("Installation log"))
        scroll = Gtk.ScrolledWindow(hexpand=True, vexpand=True)
        scroll.set_child(self.logview)
        self.append(scroll)
        # A visible way out (#299). The window's Back/Next bar is hidden
        # here, so this row takes its place. The button asks first
        # (gates.ConfirmCancelDialog, through the window).
        actions = ui.box(Gtk.Orientation.HORIZONTAL, ui.SPACING_ITEM)
        actions.set_halign(Gtk.Align.END)
        self.cancel_btn = Gtk.Button(label=_("Cancel"))
        a11y_name(self.cancel_btn, _("Cancel"))
        self.cancel_btn.connect("clicked", self._on_cancel)
        actions.append(self.cancel_btn)
        self.append(actions)

    def on_enter(self):
        self.cancel_btn.set_sensitive(True)
        if not self.steplabel.get_text():
            # Until the first event: no empty page at 0 %.
            self.steplabel.set_text(_("Starting the installation…"))
        self.win.start_install(self)

    def _on_cancel(self, *_args):
        request = getattr(self.win, "request_cancel", None)
        if request is not None:
            request()

    def append_log(self, text):
        buf = self.logview.get_buffer()
        for line in text.splitlines():
            # fisherman's protocol is machine-readable; this pane is not. The
            # protocol line goes to the log FILE (app.py); a human reads this
            # one. Neither shows the recovery key (#337): the key is for the
            # recovery-key page, which reads it from the event.
            shown = progress_parser.render_event(line)
            if shown is None and progress_parser_event(line):
                # An event with nothing to read (a tick of the bar).
                continue
            if shown is None:
                shown = line
            shown = redact.redact_recovery_key(shown, self._progress.get("recovery_key", ""))
            buf.insert(buf.get_end_iter(), shown + "\n")
        mark = buf.create_mark(None, buf.get_end_iter(), False)
        self.logview.scroll_mark_onscreen(mark)
        # The bar is driven by fisherman's newline-delimited JSON progress
        # protocol (shared/progress/README.md), parsed by the shared parser:
        # overall_pct when fisherman sends it, else cumulative_pct. No
        # frontend counts steps.
        for line in text.splitlines():
            update = progress_parser.apply_progress_event(line, self._progress)
            if update is None:
                continue
            if "source_reuse" in update:
                # The copy moves no bar: it holds until fisherman's first step.
                self.show_source_reuse()
                continue
            if update["label"] is not None:
                # For the install step the branding's "progress_title" and the
                # parser's "Installing {product}…" are the same sentence, which
                # the page title already says. Blank rather than stale.
                dup = update["label"].rstrip("…. ") == self.title.rstrip("…. ")
                self.steplabel.set_text("" if dup else update["label"])
            if update["fraction"] is not None:
                self.bar.set_fraction(update["fraction"])

    def show_source_reuse(self):
        lines = progress_parser.source_reuse_text(self._progress.get("source_reuse"),
                                                  core.BRANDING.text)
        self.reuselabel.set_text("\n".join(lines))
        self.reuselabel.set_visible(bool(lines))

    def progress_state(self):
        """The parser's state, for the cancel question (copy_cancel)."""
        return self._progress

    def recovery_key(self):
        """The key fisherman emitted, or "" for a non-TPM install."""
        return self._progress.get("recovery_key", "")

    def receipt(self):
        """The parser's view of fisherman's `receipt` event, or None (#269)."""
        return self._progress.get("receipt")

    def error(self):
        """fisherman's last `error` event as the parser keeps it, or None."""
        return self._progress.get("error")

    def can_continue(self):
        return False  # navigation unlocked by install completion


class RecoveryKeyDialog(ui.Granite.Dialog):
    """The QR code for the recovery key (spec recovery-key): a Granite.Dialog
    over the recovery-key page, drawn from the qrcode matrix onto a
    DrawingArea with cairo. No image files, no Pillow: get_matrix() is pure
    Python. No window title (HIG)."""

    def __init__(self, parent, key):
        super().__init__(transient_for=parent, modal=True)
        self.set_default_size(300, 330)
        content = self.get_content_area()
        content.set_spacing(ui.SPACING_SECTION)
        ui.set_margin(content, ui.MARGIN)
        label = Gtk.Label(xalign=0, wrap=True)
        label.set_text(_("Scan this code into a password manager, then "
                         "write the key down too."))
        content.append(label)
        self.area = Gtk.DrawingArea()
        self.area.set_content_width(240)
        self.area.set_content_height(240)
        self.area.set_vexpand(True)
        self.area.set_draw_func(self._on_draw, key)
        content.append(self.area)
        close = self.add_button(_("Close"), Gtk.ResponseType.CLOSE)
        close.add_css_class(ui.SUGGESTED)
        self.set_default_response(Gtk.ResponseType.CLOSE)

    @staticmethod
    def _on_draw(area, cairo_context, width, height, key):
        import qrcode

        box = qrcode.QRCode(border=1)
        box.add_data(key)
        box.make()
        rows = box.get_matrix()
        cell = min(width, height) / max(len(rows), 1)
        # A QR code is black on white whatever the theme: a scanner needs it.
        cairo_context.set_source_rgb(1, 1, 1)
        cairo_context.paint()
        cairo_context.set_source_rgb(0, 0, 0)
        for y, line in enumerate(rows):
            for x, dark in enumerate(line):
                if dark:
                    cairo_context.rectangle(x * cell, y * cell, cell, cell)
                    cairo_context.fill()


def qr_available():
    """Whether the QR dialog can render (the qrcode module is installed)."""
    try:
        import qrcode  # noqa: F401
    except ImportError:
        return False
    return True


class RecoveryPage(Page):
    title = core.BRANDING.text("recovery_key_title")
    next_label = _("Done")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Recovery key"))
        self.a11y_label = _("Recovery key")  # GTK4 cannot read a name back (app._show_step)
        self.body = Gtk.Label(xalign=0, wrap=True)
        self.body.set_text(core.BRANDING.text("recovery_key_body"))
        self.append(self.body)
        self.key_label = Gtk.Label(xalign=0, selectable=True, wrap=True)
        self.key_label.add_css_class(ui.MONOSPACE)
        self.append(self.key_label)
        row = ui.box(Gtk.Orientation.HORIZONTAL, ui.SPACING_ITEM)
        self.copy_btn = Gtk.Button(
            label=core.BRANDING.text("recovery_key_copy"))
        a11y_name(self.copy_btn, core.BRANDING.text("recovery_key_copy"))
        self.copy_btn.connect("clicked", self._on_copy)
        row.append(self.copy_btn)
        self.qr_btn = Gtk.Button(label=_("Show QR Code for Recovery Key"))
        a11y_name(self.qr_btn, _("Show QR Code for Recovery Key"))
        self.qr_btn.connect("clicked", self._on_qr)
        row.append(self.qr_btn)
        self.append(row)
        self.ack = Gtk.CheckButton(label=core.BRANDING.text("recovery_key_ack"))
        self.ack.connect("toggled", self._on_ack)
        self.append(self.ack)
        self.error_label = problem_label()
        self.append(self.error_label)
        self.key = ""

    def encrypted(self):
        setup = self.win.pages.get("setup")
        enc_type = setup.enc_type() if setup is not None else "none"
        return enc_type != "none"

    def should_show(self):
        try:
            return bool(self.encrypted())
        except Exception:  # noqa: BLE001 - bare doubles may lack the page
            return True

    def on_enter(self):
        self.key = ""
        self.ack.set_active(False)
        show_problem(self.error_label, None)
        if core.backend() == "daemon":
            try:
                self.key = core.get_daemon().make_recovery_key()
            except Exception as exc:  # noqa: BLE001 - recovery-key-failed
                show_problem(self.error_label, {
                    "code": "", "message": str(exc) or _(
                        "No recovery key. Do not continue without one.")})
                self.key = ""
        else:
            progress = self.win.pages.get("progress")
            self.key = progress.recovery_key() if progress else ""
        self.key_label.set_text(self.key)
        self.qr_btn.set_visible(bool(self.key) and qr_available())
        refresh = getattr(self.win, "refresh_nav", None)
        if refresh is not None:
            refresh()

    def on_leave(self):
        """Enrol the key before leaving (daemon): gnome-setup enrols on
        Done. False keeps the wizard here with the error shown."""
        if core.backend() != "daemon" or not self.key:
            return True
        disk = ""
        destination = self.win.pages.get("destination")
        selected = destination.selected_disk() if destination else None
        if selected:
            disk = selected.get("path", "")
        try:
            core.get_daemon().enroll_recovery_key(disk, self.key)
        except Exception as exc:  # noqa: BLE001 - the key is shown; retry
            # The error name of the daemon is for the log, not for a person.
            print(f"the recovery key was not enrolled: {exc}", file=sys.stderr)
            show_problem(self.error_label, {
                "code": "", "message": _(
                    "The recovery key could not be saved to the disk. It does "
                    "not unlock the disk yet. Press Done to try again.")})
            return False
        return True

    def _on_copy(self, *_args):
        ui.clipboard().set(self.key_label.get_text())

    def _on_qr(self, *_args):
        dialog = RecoveryKeyDialog(self.get_root(), self.key)
        gates.run_dialog(dialog)
        dialog.destroy()

    def _on_ack(self, _check):
        refresh = getattr(self.win, "refresh_nav", None)
        if refresh is not None:
            refresh()

    def can_continue(self):
        # No key (recovery-key-failed) never advances: the spec forbids
        # continuing without one.
        return bool(self.key) and self.ack.get_active()


class HandoffPage(Page):
    title = _("Handoff")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Handoff"))
        self.a11y_label = _("Handoff")  # GTK4 cannot read a name back (app._show_step)
        self.body = Gtk.Label(xalign=0, wrap=True)
        self.append(self.body)
        bar = ui.box(Gtk.Orientation.HORIZONTAL, ui.SPACING_ITEM)
        bar.set_halign(Gtk.Align.END)
        self.not_now_btn = a11y_name(Gtk.Button(label=_("Not now")), _("Not now"))
        self.not_now_btn.connect("clicked", lambda *_a: self.win.go(+1))
        bar.append(self.not_now_btn)
        self.continue_btn = a11y_name(
            Gtk.Button(label=_("Continue")), _("Continue"))
        self.continue_btn.add_css_class(ui.SUGGESTED)
        self.continue_btn.connect("clicked", self._on_continue)
        bar.append(self.continue_btn)
        self.append(bar)
        self.handoff_error = problem_label()
        self.append(self.handoff_error)

    def on_enter(self):
        mode, reason = self.handoff_mode()
        self.body.set_text(self.mode_text(mode, reason))
        show_problem(self.handoff_error, None)

    def handoff_mode(self):
        """(mode, reason): the daemon's Probe decides; missing means reboot
        on either backend."""
        if core.backend() != "daemon":
            return "reboot", ""
        try:
            info = daemon_client.probe_handoff(core.get_daemon().probe())
        except Exception:  # noqa: BLE001 - a Varlink error reply too
            return "reboot", ""
        return info["mode"], info["reason"]

    @staticmethod
    def mode_text(mode, reason):
        if mode == "migrate":
            text = _("The system is installed. The live session becomes "
                     "the installed system: nothing restarts, and what is "
                     "open stays open.")
        elif mode == "soft_reboot":
            text = _("The system is installed. Continuing restarts userspace "
                     "into it; the live session's files do not carry over.")
        else:
            text = _("The system is installed. Continuing restarts the "
                     "computer into it; remove the install media when asked.")
        # One word is an id for the log (btrfs-seed, el10, default of
        # fisherman/internal/handoff), not a sentence for a person.
        return text + (" " + reason if " " in reason.strip() else "")

    def _on_continue(self, *_args):
        if core.backend() == "daemon":
            try:
                result = core.get_daemon().handoff()
            except Exception as exc:  # noqa: BLE001 - handoff-failed
                show_problem(self.handoff_error, {
                    "code": "", "message": str(exc) or _(
                        "The handoff failed.")})
                return
            self.win.handoff_result = result
        self.win.go(+1)

    def can_continue(self):
        return True


class DonePage(Page):
    """How the install ended. The headline is a Granite.Placeholder (icon and
    title, `headline.props.title`); the details follow under it."""

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Done"))
        self.a11y_label = _("Done")  # GTK4 cannot read a name back (app._show_step)
        self.logo = product_logo(core.BRANDING.logo, core.IN_FLATPAK)
        self.logo.set_visible(False)
        self.append(self.logo)
        self.headline = ui.placeholder("", icon_name="process-completed")
        self.headline.set_vexpand(False)
        self.append(self.headline)
        # "installed", "cancelled" or "failed" once set_result() has run.
        self.result = ""
        self.body = Gtk.Label(xalign=0, wrap=True)
        self.append(self.body)
        # The log of a failed install: closed, and with its own scroll bar, so
        # that the buttons stay in the window.
        self.details = Gtk.Expander(label=_("Details"))
        self.details.set_visible(False)
        self.details_view = Gtk.TextView(editable=False, monospace=True,
                                         wrap_mode=Gtk.WrapMode.WORD_CHAR)
        a11y_name(self.details_view, _("Details"))
        scroll = Gtk.ScrolledWindow(hexpand=True, min_content_height=140)
        scroll.set_child(self.details_view)
        self.details.set_child(scroll)
        self.append(self.details)
        # store_label -> store_url on every frontend when the branding sets a
        # store (docs/PARITY.md); hidden otherwise.
        self.store_btn = Gtk.LinkButton(uri=core.BRANDING.store_url,
                                        label=core.BRANDING.text("store_label"))
        self.store_btn.set_visible(False)
        self.append(self.store_btn)
        self.reboot_error = problem_label()
        self.append(self.reboot_error)
        # The page's own action row, where the wizard's Back/Next bar sits on
        # every other page (the window hides that bar here). Try again shows
        # on a failed or cancelled install; Not now on an installed one.
        # The affirmative button is last (HIG providing-feedback).
        actions = ui.box(Gtk.Orientation.HORIZONTAL, ui.SPACING_ITEM)
        actions.set_halign(Gtk.Align.END)
        actions.set_valign(Gtk.Align.END)
        actions.set_vexpand(True)
        self.close_btn = Gtk.Button(label=_("Close"))
        self.close_btn.connect("clicked", self.__on_close)
        self.not_now_btn = Gtk.Button(label=_("Not now"))
        self.not_now_btn.connect("clicked", self.__on_close)
        self.not_now_btn.set_visible(False)
        self.try_btn = Gtk.Button(label=_("Try again"))
        self.try_btn.connect("clicked", self._on_try_again)
        self.try_btn.set_visible(False)
        self.log_btn = Gtk.Button(label=_("View install log"))
        self.log_btn.connect("clicked", self.__on_view_log)
        self.log_btn.set_visible(False)
        self.poweroff_btn = Gtk.Button(label=_("Power off"))
        self.poweroff_btn.connect("clicked", self.__on_poweroff)
        self.reboot_btn = Gtk.Button(
            label=core.BRANDING.text("done_restart") or _("Restart now"))
        self.reboot_btn.add_css_class(ui.SUGGESTED)
        self.reboot_btn.connect("clicked", self._on_reboot)
        for button in (self.close_btn, self.not_now_btn, self.try_btn,
                       self.log_btn, self.poweroff_btn, self.reboot_btn):
            actions.append(button)
        self.append(actions)

    def set_headline(self, text):
        self.headline.set_property("title", text)

    def headline_text(self):
        return self.headline.get_property("title")

    def _on_try_again(self, *_args):
        """Back to confirm: the person adjusts the plan and installs again."""
        self.win._enter(PAGE_ORDER.index("confirm"))

    def _on_reboot(self, *_args):
        # reboot-failed (spec done): the error shows inline with a retry
        # (this button), instead of stranding the page.
        show_problem(self.reboot_error, None)
        try:
            if core.backend() == "daemon":
                core.get_daemon().shutdown("reboot")
            else:
                core.host_run(["systemctl", "reboot"])
        except Exception as exc:  # noqa: BLE001 - reboot-failed
            show_problem(self.reboot_error, {
                "code": "", "message": str(exc) or _(
                    "Cannot restart right now. Try again.")})

    def __on_poweroff(self, *_args):
        dialog = gates.PoweroffDialog(self.get_root())
        dialog.ask()
        dialog.destroy()

    def __on_view_log(self, *_args):
        dialog = gates.InstallLogDialog(self.get_root())
        dialog.ask()
        dialog.destroy()

    def __on_close(self, *_args):
        top = self.get_root()
        if isinstance(top, Gtk.Window):
            top.close()

    def set_result(self, ok, log_tail, cancelled=False, receipt=None,
                   error=None):
        """Show how the install ended: installed, cancelled or failed.

        `cancelled` is a cancel the person confirmed, or fisherman's exit
        code 130. It is not a failure and has its own heading, the copy key
        done_cancelled_title (#299). `receipt` is the progress page's
        receipt(): the done page says what it set up for the first-boot
        check, and never that the new system started. `error` is the
        progress page's error(): a failure says whether the disk was
        changed, and when the cleanup failed or timed out
        (tuna-os/fisherman#449).

        The recovery key is not shown here: RecoveryPage owns that screen,
        and gates Done on the acknowledgement."""
        self.logo.set_visible(ok and self.logo.get_paintable() is not None)
        self.result = "installed" if ok else ("cancelled" if cancelled else "failed")
        self.details.set_visible(False)
        self.details.set_expanded(False)
        if ok:
            self.headline.set_property("icon", _themed("process-completed"))
            self.set_headline(core.BRANDING.text("done_title"))
            # Installed, restart required: never "verified". Only the new
            # system can check its own start (shared/completion/README.md).
            self.body.set_text("\n\n".join(line for line in (
                core.BRANDING.text("done_subtitle"),
                *(completion.receipt_text(receipt, core.BRANDING.text)
                  if receipt is not None or core.backend() != "daemon"
                  else ())) if line))
            self.store_btn.set_visible(bool(core.BRANDING.store_url))
            self.reboot_btn.set_visible(True)
            self.reboot_btn.set_sensitive(True)
            self.log_btn.set_visible(False)
            self.try_btn.set_visible(False)
            self.not_now_btn.set_visible(True)
            return
        self.store_btn.set_visible(False)
        self.reboot_btn.set_visible(False)
        self.not_now_btn.set_visible(False)
        self.log_btn.set_visible(True)
        self.try_btn.set_visible(True)
        if cancelled:
            self.headline.set_property("icon", _themed("dialog-warning"))
            self.set_headline(core.BRANDING.text("done_cancelled_title"))
            self.body.set_text(_(
                "You stopped the installation. The target disk holds an "
                "incomplete system: start the installer again to use it."
                "\n\nFull log: {path}").format(path=core.install_log_path()))
        else:
            self.headline.set_property("icon", _themed("dialog-error"))
            self.set_headline(core.BRANDING.text("done_failed_title"))
            tail = readable_log(log_tail)
            reason = failure_reason(error) or (tail.splitlines() or [""])[-1].strip()
            self.body.set_text("\n\n".join(line for line in (
                *progress_parser.failure_text(error, core.BRANDING.text), reason,
                _("Full log: {path}").format(path=core.install_log_path())) if line))
            self.details_view.get_buffer().set_text(tail)
            self.details.set_visible(bool(tail))


def _themed(name):
    return Gio.ThemedIcon.new(name)
