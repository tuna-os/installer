"""Unit tests for defaults/user.py username suggestion and validation logic."""

import importlib
import os
import sys
import types
import unittest
from contextlib import contextmanager
from types import SimpleNamespace
from unittest.mock import MagicMock, patch

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", ".."))


class _Template:
    def __call__(self, *args, **kwargs):
        return lambda cls: cls

    def Child(self, *args, **kwargs):
        return None


class _FakeEntry:
    def __init__(self, text=""):
        self.text = text
        self.css_classes = set()

    def get_text(self):
        return self.text

    def set_text(self, text):
        self.text = text

    def add_css_class(self, css_class):
        self.css_classes.add(css_class)

    def remove_css_class(self, css_class):
        self.css_classes.discard(css_class)


class _FakeButton:
    def __init__(self):
        self.sensitive = None

    def set_sensitive(self, sensitive):
        self.sensitive = sensitive


class _FakeRow:
    def __init__(self):
        self.visible = None

    def set_visible(self, visible):
        self.visible = visible


class _FakeLabel:
    def __init__(self):
        self.label = None
        self.visible = None
        self.css_classes = set()

    def set_label(self, label):
        self.label = label

    def set_visible(self, visible):
        self.visible = visible

    def add_css_class(self, css_class):
        self.css_classes.add(css_class)

    def remove_css_class(self, css_class):
        self.css_classes.discard(css_class)


@contextmanager
def _import_user_module_fresh():
    managed = [
        "gi",
        "gi.repository",
        "gi.repository.Adw",
        "gi.repository.Gtk",
        "bootc_installer.defaults.user",
    ]
    saved = {name: sys.modules.get(name) for name in managed}

    for name in managed:
        sys.modules.pop(name, None)

    template = _Template()
    gi_mod = types.ModuleType("gi")
    repo_mod = types.ModuleType("gi.repository")

    gtk_mod = types.ModuleType("gi.repository.Gtk")
    gtk_mod.Template = template

    adw_mod = types.ModuleType("gi.repository.Adw")
    adw_mod.Bin = object

    repo_mod.Gtk = gtk_mod
    repo_mod.Adw = adw_mod
    gi_mod.repository = repo_mod
    gi_mod.require_version = lambda *args, **kwargs: None

    sys.modules["gi"] = gi_mod
    sys.modules["gi.repository"] = repo_mod
    sys.modules["gi.repository.Gtk"] = gtk_mod
    sys.modules["gi.repository.Adw"] = adw_mod

    defaults_pkg = importlib.import_module("bootc_installer.defaults")
    if hasattr(defaults_pkg, "user"):
        delattr(defaults_pkg, "user")

    try:
        yield importlib.import_module("bootc_installer.defaults.user")
    finally:
        if hasattr(defaults_pkg, "user"):
            delattr(defaults_pkg, "user")
        for name in managed:
            sys.modules.pop(name, None)
        for name, module in saved.items():
            if module is not None:
                sys.modules[name] = module


def _make_user_step(mod, *, fullname="", username="", password="", confirm=""):
    step = SimpleNamespace(
        fullname_entry=_FakeEntry(fullname),
        username_entry=_FakeEntry(username),
        password_entry=_FakeEntry(password),
        password_confirmation=_FakeEntry(confirm),
        password_strength_row=_FakeRow(),
        password_strength_label=_FakeLabel(),
        password_length_error=_FakeLabel(),
        password_confirm_error=_FakeLabel(),
        btn_next=_FakeButton(),
        # fisherman's answer for the username (FieldCheck); no problem known.
        username_check=SimpleNamespace(ok=True),
    )
    for method_name in (
        "_BootcDefaultUsers__suggested_username",
        "_BootcDefaultUsers__on_field_changed",
        "_BootcDefaultUsers__on_fullname_changed",
        "_BootcDefaultUsers__update_password_strength",
        "_BootcDefaultUsers__update_btn_next",
        "get_finals",
    ):
        setattr(step, method_name, getattr(mod.BootcDefaultUsers, method_name).__get__(step, type(step)))
    return step


class TestSuggestedUsername(unittest.TestCase):
    def test_empty_full_name_suggests_empty_username(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod)
            self.assertEqual(step._BootcDefaultUsers__suggested_username(""), "")

    def test_full_name_with_spaces_uses_first_token_lowercased(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod)
            self.assertEqual(step._BootcDefaultUsers__suggested_username("Jane Doe"), "jane")

    def test_unicode_characters_are_stripped_to_ascii_subset(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod)
            self.assertEqual(step._BootcDefaultUsers__suggested_username("José Ángel"), "jos")

    def test_numbers_are_preserved_in_suggested_username(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod)
            self.assertEqual(step._BootcDefaultUsers__suggested_username("R2D2 Unit"), "r2d2")


class TestUsernameAutofillBehavior(unittest.TestCase):
    def test_full_name_change_autofills_blank_username(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, fullname="Jane Doe")
            step._BootcDefaultUsers__on_fullname_changed(step.fullname_entry)
            self.assertEqual(step.username_entry.get_text(), "jane")

    def test_full_name_change_updates_previous_auto_suggestion(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, fullname="Alice Example", username="jane")
            step._BootcDefaultUsers__prev_fullname = "Jane Doe"
            step._BootcDefaultUsers__on_fullname_changed(step.fullname_entry)
            self.assertEqual(step.username_entry.get_text(), "alice")

    def test_full_name_change_keeps_manual_username_override(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, fullname="Alice Example", username="custom-user")
            step._BootcDefaultUsers__prev_fullname = "Jane Doe"
            step._BootcDefaultUsers__on_fullname_changed(step.fullname_entry)
            self.assertEqual(step.username_entry.get_text(), "custom-user")


class TestUsernameValidation(unittest.TestCase):
    """The username rule is fisherman's (`validate --json --partial -`); the
    page only requires that a name was typed."""

    def test_a_problem_fisherman_reports_disables_next(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, username="root", password="abcdefgh", confirm="abcdefgh")
            step.username_check = SimpleNamespace(ok=False)
            step._BootcDefaultUsers__on_field_changed()
            self.assertFalse(step.btn_next.sensitive)

    def test_single_character_username_is_accepted(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, username="a", password="abcdefgh", confirm="abcdefgh")
            step._BootcDefaultUsers__on_field_changed()
            self.assertNotIn("error", step.username_entry.css_classes)
            self.assertTrue(step.btn_next.sensitive)

    def test_an_empty_username_disables_next(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, username="", password="abcdefgh", confirm="abcdefgh")
            step._BootcDefaultUsers__on_field_changed()
            self.assertFalse(step.btn_next.sensitive)

    def test_the_page_carries_no_username_pattern(self):
        import pathlib
        src = (pathlib.Path(__file__).resolve().parents[2]
               / "bootc_installer" / "defaults" / "user.py").read_text()
        self.assertNotIn("[a-z_][a-z0-9_-]", src)
        self.assertIn('FieldCheck(', src)
        self.assertIn('"user.username"', src)


class TestPasswordStrength(unittest.TestCase):
    def test_empty_password_hides_strength_row(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod)
            step._BootcDefaultUsers__update_password_strength("")
            self.assertFalse(step.password_strength_row.visible)

    def test_lowercase_only_password_is_marked_weak(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod)
            step._BootcDefaultUsers__update_password_strength("lowercase")
            self.assertTrue(step.password_strength_row.visible)
            self.assertEqual(step.password_strength_label.label, "Weak")
            self.assertEqual(step.password_strength_label.css_classes, {"error"})

    def test_password_with_special_characters_can_be_strong(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod)
            step._BootcDefaultUsers__update_password_strength("Valid1!A")
            self.assertEqual(step.password_strength_label.label, "Strong")
            self.assertEqual(step.password_strength_label.css_classes, {"success"})

    def test_mismatched_confirmation_marks_error_and_disables_next(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, username="jane", password="Valid1!A", confirm="nope")
            step._BootcDefaultUsers__on_field_changed()
            self.assertIn("error", step.password_confirmation.css_classes)
            self.assertTrue(step.password_confirm_error.visible)
            self.assertEqual(step.password_confirm_error.label, "The passwords do not match.")
            self.assertFalse(step.btn_next.sensitive)

    def test_short_matching_password_disables_next_and_shows_length_error(self):
        with _import_user_module_fresh() as mod:
            for short in ("a", "abc", "1234567"):
                with self.subTest(short=short):
                    step = _make_user_step(mod, username="jane", password=short, confirm=short)
                    step._BootcDefaultUsers__on_field_changed()
                    self.assertIn("error", step.password_entry.css_classes)
                    self.assertTrue(step.password_length_error.visible)
                    self.assertEqual(
                        step.password_length_error.label,
                        "Password must be at least 8 characters.",
                    )
                    self.assertFalse(step.password_confirm_error.visible)
                    self.assertEqual(step.password_strength_label.label, "Weak")
                    self.assertFalse(step.btn_next.sensitive)

    def test_eight_char_matching_password_clears_length_error_and_enables_next(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, username="jane", password="abcdefgh", confirm="abcdefgh")
            step._BootcDefaultUsers__on_field_changed()
            self.assertNotIn("error", step.password_entry.css_classes)
            self.assertFalse(step.password_length_error.visible)
            self.assertFalse(step.password_confirm_error.visible)
            self.assertTrue(step.btn_next.sensitive)

    def test_short_mismatched_passwords_show_both_length_and_mismatch_errors(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, username="jane", password="a", confirm="b")
            step._BootcDefaultUsers__on_field_changed()
            self.assertTrue(step.password_length_error.visible)
            self.assertTrue(step.password_confirm_error.visible)
            self.assertEqual(step.password_confirm_error.label, "The passwords do not match.")
            self.assertFalse(step.btn_next.sensitive)

    def test_matching_after_mismatch_hides_confirm_error(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, username="jane", password="Valid1!A", confirm="nope")
            step._BootcDefaultUsers__on_field_changed()
            self.assertTrue(step.password_confirm_error.visible)

            step.password_confirmation.set_text("Valid1!A")
            step._BootcDefaultUsers__on_field_changed()
            self.assertNotIn("error", step.password_confirmation.css_classes)
            self.assertFalse(step.password_confirm_error.visible)
            self.assertEqual(step.password_confirm_error.label, "")
            self.assertTrue(step.btn_next.sensitive)

    def test_minimum_password_length_constant_matches_threshold(self):
        from bootc_installer.utils.user_step import MIN_PASSWORD_LENGTH

        with _import_user_module_fresh() as mod:
            self.assertEqual(mod.MIN_PASSWORD_LENGTH, 8)
            self.assertEqual(mod.MIN_PASSWORD_LENGTH, MIN_PASSWORD_LENGTH)

    def test_blueprint_places_length_error_in_password_group_before_confirm(self):
        import pathlib

        blp = (
            pathlib.Path(__file__).resolve().parents[2]
            / "bootc_installer" / "gtk" / "default-users.blp"
        ).read_text(encoding="utf-8")

        username_pos = blp.index("username_entry")
        password_pos = blp.index("password_entry")
        length_err_pos = blp.index("password_length_error")
        confirm_pos = blp.index("password_confirmation")
        confirm_err_pos = blp.index("password_confirm_error")

        self.assertLess(username_pos, password_pos)
        self.assertLess(password_pos, length_err_pos)
        self.assertLess(length_err_pos, confirm_pos)
        self.assertLess(confirm_pos, confirm_err_pos)
        # Username and password must be in separate PreferencesGroups so
        # username_message and password_length_error sit under their own fields.
        self.assertIn("Adw.PreferencesGroup", blp[username_pos:password_pos])
        self.assertIn("Adw.PreferencesGroup", blp[length_err_pos:confirm_pos])


class TestGetFinals(unittest.TestCase):
    def test_blank_username_returns_empty_user_payload(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(mod, fullname="Jane Doe", password="secret")
            self.assertEqual(
                step.get_finals(),
                {"user": {"username": "", "fullname": "", "password": "", "groups": []}},
            )

    def test_filled_username_returns_stripped_fullname_password_and_default_groups(self):
        with _import_user_module_fresh() as mod:
            step = _make_user_step(
                mod,
                fullname="  Jane Doe  ",
                username="jane",
                password="Valid1!A",
            )
            self.assertEqual(
                step.get_finals(),
                {
                    "user": {
                        "username": "jane",
                        "fullname": "Jane Doe",
                        "password": "Valid1!A",
                        "groups": mod._DEFAULT_GROUPS,
                    }
                },
            )


def test_password_strength_does_not_push_confirm_password_down():
    """#712: the strength row appears while typing, so it goes below."""
    blp_path = os.path.join(os.path.dirname(__file__), "..", "..", "bootc_installer", "gtk",
                            "default-users.blp")
    with open(blp_path, encoding="utf-8") as fh:
        blp = fh.read()
    assert blp.index("password_confirmation {") < blp.index("password_strength_row {")


class TestRetranslate(unittest.TestCase):
    def test_retranslate_updates_password_errors_and_strength(self):
        with _import_user_module_fresh() as mod:
            step = mod.BootcDefaultUsers.__new__(mod.BootcDefaultUsers)
            step.page_header = MagicMock()
            step.fullname_entry = MagicMock()
            step.username_entry = MagicMock()
            step.password_entry = MagicMock()
            step.password_entry.get_text.return_value = "short"
            step.password_confirmation = MagicMock()
            step.password_confirmation.get_text.return_value = "different"
            step.password_strength_row = MagicMock()
            step.password_strength_label = MagicMock()
            step.password_length_error = MagicMock()
            step.password_confirm_error = MagicMock()
            step.btn_next = MagicMock()

            with patch.object(mod, "_", side_effect=lambda s: f"DE:{s}"):
                step.retranslate()

            step.password_length_error.set_label.assert_called_once_with(
                f"DE:Password must be at least {mod.MIN_PASSWORD_LENGTH} characters."
            )
            step.password_confirm_error.set_label.assert_called_once_with(
                "DE:The passwords do not match."
            )
            step.password_strength_label.set_label.assert_called_once_with("DE:Weak")


if __name__ == "__main__":
    unittest.main()
