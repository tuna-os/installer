import re
import logging
from gettext import gettext as _

from gi.repository import Adw, Gtk

from bootc_shared.account import DEFAULT_GROUPS as _DEFAULT_GROUPS
from bootc_installer.utils.field_check import FieldCheck
from bootc_installer.utils.user_step import MIN_PASSWORD_LENGTH, user_step_shows

logger = logging.getLogger("Installer::User")

# The groups of the first account are the shared list
# (shared/account/groups.json, kept in utils/account.py). The Processor
# applies the operator's list from the system recipe.


@Gtk.Template(resource_path="/org/bootcinstaller/Installer/gtk/default-users.ui")
class BootcDefaultUsers(Adw.Bin):
    __gtype_name__ = "BootcDefaultUsers"

    page_header        = Gtk.Template.Child()
    btn_next           = Gtk.Template.Child()
    fullname_entry     = Gtk.Template.Child()
    username_entry     = Gtk.Template.Child()
    password_entry     = Gtk.Template.Child()
    password_confirmation = Gtk.Template.Child()
    password_strength_row = Gtk.Template.Child()
    password_strength_label = Gtk.Template.Child()
    password_length_error = Gtk.Template.Child()
    password_confirm_error = Gtk.Template.Child()

    def __init__(self, window, distro_info, key, step, **kwargs):
        super().__init__(**kwargs)
        self.__window = window
        self.__key = key
        self.__step = step
        self.delta = False

        # The phone account last put into the entries.
        self.__applied_companion = None
        # Called once fisherman answers for the username (wait_for_phone_check).
        self.__after_check = None

        # The username rule is fisherman's (`fisherman validate --json
        # --partial -`): it also refuses names the target already has, such
        # as root or wheel, which a pattern here never could. A username
        # fisherman refused used to fail in the configure step, after the OS
        # was on disk.
        self.username_message = Gtk.Label(xalign=0, wrap=True, margin_top=6)
        self.username_message.add_css_class("error")
        # What a phone's account lacks, when the page shows because of it.
        self.phone_message = Gtk.Label(xalign=0, wrap=True, margin_top=6, visible=False)
        self.phone_message.add_css_class("error")
        group = self.username_entry.get_ancestor(Adw.PreferencesGroup)
        if group is not None:
            group.add(self.username_message)
            group.add(self.phone_message)
        self.username_check = FieldCheck(
            window, self.username_entry, "user.username",
            lambda text: {"user": {"username": text.strip()}},
            self.username_message, on_change=self.__on_username_checked)

        self.fullname_entry.connect("changed", self.__on_fullname_changed)
        self.username_entry.connect("changed", self.__on_field_changed)
        self.password_entry.connect("changed", self.__on_field_changed)
        self.password_confirmation.connect("changed", self.__on_field_changed)
        for entry in (self.fullname_entry, self.username_entry, self.password_entry):
            entry.connect("changed", self.__update_phone_message)
        self.btn_next.connect("clicked", self.__window.next)

        # The account a phone sent, if one did. Every step is built at start,
        # before any phone can have sent anything, so the real work is in
        # on_shown(); this covers a window built after the fact.
        self.apply_phone_account()

        self.__update_btn_next()

    def on_shown(self, context=None):
        """The window calls this each time the page becomes current."""
        self.apply_phone_account()

    def accepts_phone_account(self) -> bool:
        """Whether a phone sent the account and nothing is left to ask, so
        going forward can leave this page out (#816). A username that
        fisherman has not answered for yet is not accepted."""
        self.apply_phone_account()
        return (self.__applied_companion is not None
                and not self.username_check.pending
                and bool(self.fullname_entry.get_text().strip())
                and self.btn_next.get_sensitive())

    def wait_for_phone_check(self, resume) -> bool:
        """True when fisherman has not yet answered for a phone's username;
        `resume` is then called once it has. A later call replaces it."""
        self.apply_phone_account()
        if self.__applied_companion is None or not self.username_check.pending:
            return False
        self.__after_check = resume
        return True

    def __on_username_checked(self):
        self.__update_btn_next()
        resume, self.__after_check = self.__after_check, None
        if resume is not None:
            resume()

    def apply_phone_account(self):
        """Put the account from the phone companion into the entries.

        Once per submission: a later visit must not undo what the user then
        typed here. A new submission (the user went back and scanned again)
        is a new object and applies again.
        """
        config = getattr(self.__window, "companion_config", None)
        if not isinstance(config, dict) or config is self.__applied_companion:
            return
        self.__applied_companion = config
        logger.info("Filling in the account from the Phone Companion.")
        # Full name first: its handler suggests a username, and the one the
        # phone sent must win.
        if isinstance(config.get("fullname"), str):
            self.fullname_entry.set_text(config["fullname"])
        if isinstance(config.get("username"), str):
            self.username_entry.set_text(config["username"])
        if isinstance(config.get("password"), str):
            self.password_entry.set_text(config["password"])
            self.password_confirmation.set_text(config["password"])
        self.__update_btn_next()
        self.__update_phone_message()

    def should_show(self, context: dict) -> bool:
        """Show this step only when the selected image requires user creation."""
        return user_step_shows(self.__window, context)

    def test_auto_advance(self):
        self.btn_next.emit("clicked")

    def get_finals(self):
        username = self.username_entry.get_text().strip()
        if not username:
            return {"user": {"username": "", "fullname": "", "password": "", "groups": []}}
        return {
            "user": {
                "username": username,
                "fullname": self.fullname_entry.get_text().strip(),
                "password": self.password_entry.get_text(),
                "groups": list(_DEFAULT_GROUPS),
            }
        }

    # ── Handlers ──────────────────────────────────────────────────────────────

    def __on_fullname_changed(self, entry):
        """Auto-suggest a username from the full name."""
        fullname = entry.get_text()
        current_username = self.username_entry.get_text()
        # Only auto-fill if the user hasn't typed a username yet.
        if current_username == "" or current_username == self.__suggested_username(
            self.__prev_fullname if hasattr(self, "_BootcDefaultUsers__prev_fullname") else ""
        ):
            suggested = self.__suggested_username(fullname)
            self.username_entry.set_text(suggested)
        self.__prev_fullname = fullname
        self.__on_field_changed(entry)

    def __suggested_username(self, fullname: str) -> str:
        """Derive a lowercase alphanumeric username from a full name."""
        name = fullname.lower().split()[0] if fullname.strip() else ""
        return re.sub(r"[^a-z0-9_-]", "", name)

    def __on_field_changed(self, *args):
        password = self.password_entry.get_text()
        confirm  = self.password_confirmation.get_text()

        # The password rules stay here: fisherman accepts any password,
        # including an empty one (VALIDATE.md, "Not fisherman rules").
        too_short = bool(password) and len(password) < MIN_PASSWORD_LENGTH
        if too_short:
            self.password_entry.add_css_class("error")
            self.password_length_error.set_label(
                _("Password must be at least %d characters.") % MIN_PASSWORD_LENGTH
            )
            self.password_length_error.set_visible(True)
        else:
            self.password_entry.remove_css_class("error")
            self.password_length_error.set_label("")
            self.password_length_error.set_visible(False)

        passwords_match = password == confirm and bool(password)
        if confirm and not passwords_match:
            self.password_confirmation.add_css_class("error")
            self.password_confirm_error.set_label(_("The passwords do not match."))
            self.password_confirm_error.set_visible(True)
        else:
            self.password_confirmation.remove_css_class("error")
            self.password_confirm_error.set_label("")
            self.password_confirm_error.set_visible(False)

        self.__update_password_strength(password)
        self.__update_btn_next()

    def __update_password_strength(self, password: str):
        """Show a simple password strength indicator."""
        if not password:
            self.password_strength_row.set_visible(False)
            return
        self.password_strength_row.set_visible(True)
        score = 0
        if len(password) >= MIN_PASSWORD_LENGTH:
            score += 1
        if len(password) >= 12:
            score += 1
        if re.search(r"[A-Z]", password):
            score += 1
        if re.search(r"[0-9]", password):
            score += 1
        if re.search(r"[^a-zA-Z0-9]", password):
            score += 1

        if score <= 1:
            label, color = _("Weak"), "error"
        elif score <= 2:
            label, color = _("Fair"), "warning"
        elif score <= 3:
            label, color = _("Good"), "success"
        else:
            label, color = _("Strong"), "success"

        self.password_strength_label.set_label(label)
        for cls in ("error", "warning", "success"):
            if cls == color:
                self.password_strength_label.add_css_class(cls)
            else:
                self.password_strength_label.remove_css_class(cls)

    def __update_btn_next(self):
        username = self.username_entry.get_text().strip()
        password = self.password_entry.get_text()
        confirm  = self.password_confirmation.get_text()

        # A user page needs a user (the image has no other way to log in);
        # whether the name is acceptable is fisherman's answer.
        username_check = getattr(self, "username_check", None)
        username_ok = bool(username) and (username_check is None or username_check.ok)
        password_ok = len(password) >= MIN_PASSWORD_LENGTH and password == confirm

        self.btn_next.set_sensitive(username_ok and password_ok)

    def __update_phone_message(self, *args):
        """Name the fields that a phone's account left empty. A value that is
        there but wrong has its own message under the entries."""
        if getattr(self, "phone_message", None) is None:
            return  # a page built without __init__ (the unit tests)
        missing = []
        if self.__applied_companion is not None:
            missing = [label for entry, label in (
                (self.fullname_entry, _("Name")),
                (self.username_entry, _("Username")),
                (self.password_entry, _("Password")),
            ) if not entry.get_text().strip()]
        self.phone_message.set_label(
            _("Still needed: %s") % ", ".join(missing) if missing else "")
        self.phone_message.set_visible(bool(missing))

    def retranslate(self):
        if getattr(self, "page_header", None) is not None:
            self.page_header.title = _("Create User")
            self.page_header.subtitle = _("Provide details for your user account")
        self.fullname_entry.set_title(_("Name"))
        self.username_entry.set_title(_("Username"))
        self.password_entry.set_title(_("Password"))
        self.password_confirmation.set_title(_("Confirm Password"))
        self.btn_next.set_tooltip_text(_("Next"))
        if self.password_entry.get_text() or self.password_confirmation.get_text():
            self.__on_field_changed()
        self.__update_phone_message()
