# encryption.py
#
# Copyright 2024 mirkobrombin
#
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU General Public License as published by
# the Free Software Foundationat version 3 of the License.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU General Public License for more details.
#
# You should have received a copy of the GNU General Public License
# along with this program.  If not, see <http://www.gnu.org/licenses/>.

import logging
from gettext import gettext as _

from gi.repository import Adw, Gtk

logger = logging.getLogger(__name__)

from bootc_shared import validate as fisherman_validate
from bootc_installer.utils import copy as copy_text

# Reversible minimum length matching the existing strength threshold.
MIN_PASSPHRASE_LENGTH = 8

# The encryption types in display order, with needs_passphrase and
# needs_tpm2: fisherman's data/encryption-choices.json, read through the
# shared reader (shared/recipe/encryption-choices.json, which the build
# installs with the bootc_shared package). [] when the file is missing or
# unreadable, so the page shows an error and blocks Next instead of
# crashing the import or silently installing unencrypted.
try:
    ENCRYPTION_CHOICES = fisherman_validate.load_choices()
except (OSError, ValueError) as exc:
    logger.error("Failed to load encryption choices: %s", exc)
    ENCRYPTION_CHOICES = []


def offered_encryption_types(has_tpm2):
    """The ids this machine may offer, in display order.

    Niri's offeredEncryptionTypes (frontends/niri/ui/installer.qml): every
    choice whose needs_tpm2 flag is set is hidden without a usable TPM 2.0.
    Flag-driven, never name-driven — the file owns the flags.
    """
    return [c["type"] for c in ENCRYPTION_CHOICES
            if has_tpm2 or not c.get("needs_tpm2")]


def needs_passphrase_for(enc_type):
    """Whether `enc_type` takes a passphrase (needs_passphrase in the file).

    True when the choices are unknown or none is selected: a passphrase
    demanded in error only holds Next, while one skipped in error writes an
    unusable recipe.
    """
    if not ENCRYPTION_CHOICES or not enc_type:
        return True
    if fisherman_validate.choice(enc_type, ENCRYPTION_CHOICES) is None:
        return True
    return fisherman_validate.needs_passphrase(enc_type, ENCRYPTION_CHOICES)


def needs_tpm2(enc_type):
    """Whether `enc_type` unlocks with the TPM (needs_tpm2 in the file)."""
    return bool((fisherman_validate.choice(enc_type, ENCRYPTION_CHOICES) or {}).get("needs_tpm2"))


def default_encryption_type(offered, secure_boot_off=False):
    """The choice selected when the page opens: the last offered one that
    encrypts and keeps a passphrase. That is the TPM choice with a
    passphrase fallback on a machine with a TPM 2.0 and plain passphrase
    encryption on one without, as the two switches defaulted before. "none"
    when no offered choice qualifies, else the first offered choice, or
    None when nothing is offered.

    With Secure Boot off the TPM hands the key to anything started on the
    computer, so the choices that use it are not preselected
    (tuna-os/ohio#590).
    """
    fit = [t for t in offered
           if (fisherman_validate.choice(t, ENCRYPTION_CHOICES) or {}).get("encrypted")
           and needs_passphrase_for(t)
           and not (secure_boot_off and needs_tpm2(t))]
    if fit:
        return fit[-1]
    if "none" in offered:
        return "none"
    return offered[0] if offered else None


@Gtk.Template(resource_path="/org/bootcinstaller/Installer/gtk/default-encryption.ui")
class BootcDefaultEncryption(Adw.Bin):
    __gtype_name__ = "BootcDefaultEncryption"

    btn_next = Gtk.Template.Child()
    page_header = Gtk.Template.Child()

    choices_group = Gtk.Template.Child()

    encryption_pass_entry = Gtk.Template.Child()
    encryption_pass_entry_confirm = Gtk.Template.Child()
    strength_label = Gtk.Template.Child()
    confirm_error_label = Gtk.Template.Child()

    password_filled = False
    # Whether this machine has a TPM 2.0 (shared/tpm/README.md). Set once in
    # __init__; False until then so a half-built page never offers TPM.
    has_tpm2 = False
    # Whether the probe says Secure Boot is off.
    secure_boot_off = False
    _choices_error_row = None

    def __init__(self, window, distro_info, key, step, **kwargs):
        super().__init__(**kwargs)
        self.__window = window
        self.__distro_info = distro_info
        self.__key = key
        self.__step = step
        self.delta = False

        # State first: select_type() below flips radio buttons, whose
        # toggled handlers read it. _syncing holds them still while the
        # page sets a button itself.
        self.selected_type = None
        self.offered_types = []
        self.choice_checks = {}
        self._syncing = False

        self.btn_next.connect("clicked", self.__window.next)
        self.encryption_pass_entry.connect(
            "changed", self.__on_password_changed)
        self.encryption_pass_entry_confirm.connect(
            "changed", self.__on_password_changed
        )

        # One radio row per choice in encryption-choices.json, each with
        # its own label and what happens at boot (the shared copy keys, the
        # words every frontend uses). Without a TPM 2.0 the needs_tpm2
        # choices are not offered at all: they used to be switchable on
        # every machine and produced a recipe that failed at enrolment,
        # after the disk had been partitioned (shared/tpm/README.md).
        # BOOTC_INSTALLER_FAKE_TPM forces them for screenshots.
        from bootc_installer.core.system import Systeminfo
        self.has_tpm2 = Systeminfo.has_tpm2()
        self.offered_types = offered_encryption_types(self.has_tpm2)
        self.secure_boot_off = Systeminfo.secure_boot_off()
        if self.offered_types:
            self.__build_choice_rows(window)
        else:
            self.__build_choices_error_row()

        default = default_encryption_type(self.offered_types,
                                          self.secure_boot_off)
        if default is not None:
            self.select_type(default)
        else:
            self.encryption_pass_entry.set_sensitive(False)
            self.encryption_pass_entry_confirm.set_sensitive(False)
        self.__update_btn_next()

    def should_show(self, context: dict) -> bool:
        return True

    def test_auto_advance(self):
        # Ensure encryption is off — TPM2 won't work on virtual/loop disks
        if "none" in self.offered_types:
            self.select_type("none")
        if self.selected_type in self.offered_types:
            self.btn_next.emit("clicked")

    def get_finals(self):
        # The ids come from the choices file, never from a literal here.
        selected = self.selected_type
        if selected not in self.offered_types or selected == "none":
            return {"encryption": {"use_encryption": False, "encryption_key": ""}}
        payload = {"use_encryption": True, "type": selected}
        if needs_passphrase_for(selected):
            payload["encryption_key"] = self.encryption_pass_entry.get_text()
            return self.__with_typed_layout({"encryption": payload})
        payload["encryption_key"] = ""
        return {"encryption": payload}

    @staticmethod
    def __with_typed_layout(finals):
        """Add the live session's layout, the one the passphrase is typed
        in. The recipe uses it only when no keyboard step chose a layout
        (#411, processor.region_fields)."""
        from bootc_installer.utils.live_keyboard import active_layout
        layout = active_layout()
        if layout:
            finals["passphrase_keyboard"] = layout
        return finals

    def __build_choices_error_row(self):
        row = Adw.ActionRow()
        self._choices_error_row = row
        self.__label_choices_error_row()
        row.add_prefix(Gtk.Image.new_from_icon_name("dialog-error-symbolic"))
        row.add_css_class("error")
        self.choices_group.add(row)

    def __label_choices_error_row(self):
        self._choices_error_row.set_title(_("Encryption options unavailable"))
        self._choices_error_row.set_subtitle(_(
            "The encryption configuration could not be loaded. "
            "Installation cannot continue."
        ))

    def __build_choice_rows(self, window):
        anchor = None
        for enc_type in self.offered_types:
            subtitle = copy_text.encryption_text(window, enc_type, "_description")
            if self.secure_boot_off and needs_tpm2(enc_type):
                subtitle = _("Secure Boot is off, so anyone who has this "
                             "computer can open the disk.")
            row = Adw.ActionRow(
                title=copy_text.encryption_text(window, enc_type, "_label") or enc_type,
                subtitle=subtitle,
            )
            check = Gtk.CheckButton()
            if anchor is None:
                anchor = check
            else:
                check.set_group(anchor)
            row.add_prefix(check)
            row.set_activatable_widget(check)
            check.connect("toggled", self.__on_choice_toggled, enc_type)
            self.choices_group.add(row)
            self.choice_checks[enc_type] = check

    def __on_choice_toggled(self, check, enc_type):
        if self._syncing or not check.get_active():
            return
        self.select_type(enc_type)

    def select_type(self, enc_type):
        """Make `enc_type` the chosen encryption: the radio, the passphrase
        inputs (usable only when needs_passphrase) and Next follow it."""
        if enc_type not in self.offered_types:
            return
        self.selected_type = enc_type
        check = self.choice_checks.get(enc_type)
        if check is not None and not check.get_active():
            self._syncing = True
            try:
                check.set_active(True)
            finally:
                self._syncing = False
        takes_passphrase = needs_passphrase_for(enc_type)
        self.encryption_pass_entry.set_sensitive(takes_passphrase)
        self.encryption_pass_entry_confirm.set_sensitive(takes_passphrase)
        self.page_header.icon_name = ("changes-allow-symbolic"
                                      if enc_type == "none"
                                      else "changes-prevent-symbolic")
        self.__on_password_changed()

    def __clear_passphrase_feedback(self):
        self.password_filled = False
        self.encryption_pass_entry.remove_css_class("error")
        self.encryption_pass_entry_confirm.remove_css_class("error")
        self.confirm_error_label.set_text("")
        self.confirm_error_label.set_visible(False)
        self.strength_label.set_text("")
        for cls in ("error", "warning", "success"):
            self.strength_label.remove_css_class(cls)
        self.strength_label.set_visible(False)

    def __on_password_changed(self, *args):
        if (
            self.selected_type not in self.offered_types
            or not needs_passphrase_for(self.selected_type)
        ):
            self.__clear_passphrase_feedback()
            self.__update_btn_next()
            return

        password = self.encryption_pass_entry.get_text()
        confirm = self.encryption_pass_entry_confirm.get_text()

        # Passphrase length and match validation
        valid_length = len(password) >= MIN_PASSPHRASE_LENGTH
        passwords_match = bool(password) and password == confirm
        self.password_filled = valid_length and passwords_match

        if confirm and not passwords_match:
            self.encryption_pass_entry_confirm.add_css_class("error")
            self.confirm_error_label.set_text(_("The passwords do not match."))
            self.confirm_error_label.set_visible(True)
        else:
            self.encryption_pass_entry_confirm.remove_css_class("error")
            self.confirm_error_label.set_text("")
            self.confirm_error_label.set_visible(False)

        # Real-time length and strength feedback
        if not password:
            self.encryption_pass_entry.remove_css_class("error")
            self.strength_label.set_visible(False)
        elif not valid_length:
            self.encryption_pass_entry.add_css_class("error")
            self.strength_label.set_text(
                _("Passphrase must be at least %d characters.") % MIN_PASSPHRASE_LENGTH
            )
            self.strength_label.remove_css_class("success")
            self.strength_label.remove_css_class("warning")
            self.strength_label.add_css_class("error")
            self.strength_label.set_visible(True)
        else:
            self.encryption_pass_entry.remove_css_class("error")
            has_upper = any(c.isupper() for c in password)
            has_lower = any(c.islower() for c in password)
            has_digit = any(c.isdigit() for c in password)
            has_symbol = any(not c.isalnum() for c in password)
            variety = sum([has_upper, has_lower, has_digit, has_symbol])
            length = len(password)

            if variety < 2:
                self.strength_label.set_text(_("Weak — make it longer or more complex"))
                self.strength_label.remove_css_class("success")
                self.strength_label.remove_css_class("warning")
                self.strength_label.add_css_class("error")
            elif length < 12 or variety < 3:
                self.strength_label.set_text(_("Fair — consider making it longer"))
                self.strength_label.remove_css_class("error")
                self.strength_label.remove_css_class("success")
                self.strength_label.add_css_class("warning")
            else:
                self.strength_label.set_text(_("Strong passphrase"))
                self.strength_label.remove_css_class("error")
                self.strength_label.remove_css_class("warning")
                self.strength_label.add_css_class("success")
            self.strength_label.set_visible(True)

        self.__update_btn_next()

    def __update_btn_next(self):
        # A chosen type that takes no passphrase (none, the TPM-only
        # choice) needs no typed-twice password before Next. When no valid
        # choice is offered or selected, Next stays disabled.
        selected = self.selected_type
        if selected not in self.offered_types:
            rule = False
        elif not needs_passphrase_for(selected):
            rule = True
        else:
            rule = self.password_filled
        self.btn_next.set_sensitive(rule)

    def retranslate(self):
        if getattr(self, "page_header", None) is not None:
            self.page_header.title = _("Disk Encryption")
            self.page_header.subtitle = _("Choose how to protect the data on your disk.")
        self.encryption_pass_entry.set_title(_("Password"))
        self.encryption_pass_entry_confirm.set_title(_("Confirm Password"))
        self.btn_next.set_tooltip_text(_("Next"))
        if self._choices_error_row is not None:
            self.__label_choices_error_row()
        if self.encryption_pass_entry.get_text() or self.encryption_pass_entry_confirm.get_text():
            self.__on_password_changed()
