"""Unit tests for defaults/encryption.py pure logic."""

import importlib
import os
import sys
import types
import unittest
from unittest.mock import MagicMock, patch

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", ".."))


class _StubWidget:
    def __init__(self, *args, **kwargs):
        pass

    def get_text(self):
        return ""

    def set_text(self, value):
        pass

    def get_active(self):
        return False

    def set_visible(self, value):
        pass

    def set_sensitive(self, value):
        pass

    def remove_css_class(self, css_class):
        pass

    def add_css_class(self, css_class):
        pass


class _Template:
    def __call__(self, *args, **kwargs):
        return lambda cls: cls

    def Child(self, *args, **kwargs):
        return None


def _build_gi_stubs():
    gi_mod = types.ModuleType("gi")
    repo_mod = types.ModuleType("gi.repository")

    gtk_mod = types.ModuleType("gi.repository.Gtk")
    gtk_mod.Template = _Template()
    gtk_mod.Box = _StubWidget

    adw_mod = types.ModuleType("gi.repository.Adw")
    for widget in [
        "Bin",
        "ActionRow",
        "Window",
        "EntryRow",
        "ComboRow",
        "SwitchRow",
        "PreferencesGroup",
        "PreferencesPage",
        "ExpanderRow",
    ]:
        setattr(adw_mod, widget, _StubWidget)

    gobject_mod = types.ModuleType("gi.repository.GObject")
    gobject_mod.Property = lambda *args, **kwargs: (lambda f: property(f))

    for name, mod in [
        ("Gtk", gtk_mod),
        ("Adw", adw_mod),
        ("GObject", gobject_mod),
        ("GLib", MagicMock()),
    ]:
        setattr(repo_mod, name, mod)
        sys.modules[f"gi.repository.{name}"] = mod

    gi_mod.repository = repo_mod
    gi_mod.require_version = lambda *args, **kwargs: None
    sys.modules["gi"] = gi_mod
    sys.modules["gi.repository"] = repo_mod


def _import_encryption_fresh():
    managed_modules = [
        "gi",
        "gi.repository",
        "gi.repository.Gtk",
        "gi.repository.Adw",
        "gi.repository.GObject",
        "gi.repository.GLib",
    ]
    originals = {name: sys.modules.get(name) for name in managed_modules}

    _build_gi_stubs()
    sys.modules.pop("bootc_installer.defaults.encryption", None)
    import bootc_installer.defaults as defaults_pkg

    defaults_pkg.__dict__.pop("encryption", None)

    try:
        mod = importlib.import_module("bootc_installer.defaults.encryption")
        mod._ = lambda text: text
        return mod
    finally:
        for name, original in originals.items():
            if original is None:
                sys.modules.pop(name, None)
            else:
                sys.modules[name] = original


class TestBootcDefaultEncryptionShouldShow(unittest.TestCase):
    def setUp(self):
        self.mod = _import_encryption_fresh()

    def test_should_show_always_returns_true(self):
        obj = self.mod.BootcDefaultEncryption.__new__(self.mod.BootcDefaultEncryption)

        for context in ({}, {"offline_install": True}, {"disk_count": 1}):
            with self.subTest(context=context):
                self.assertIs(obj.should_show(context), True)


class _FakeCheck:
    """Gtk.CheckButton: a radio that emits toggled on a change."""

    def __init__(self):
        self.active = False
        self.group = None
        self.members = [self]
        self.handlers = []

    def set_group(self, group):
        self.group = group
        group.members.append(self)
        self.members = group.members

    def connect(self, signal, handler, *args):
        assert signal == "toggled"
        self.handlers.append((handler, args))

    def get_active(self):
        return self.active

    def set_active(self, value):
        if value == self.active:
            return
        if value:
            for member in self.members:
                if member is not self and member.active:
                    member.set_active(False)
        self.active = value
        for handler, args in self.handlers:
            handler(self, *args)


class _FakeRow:
    def __init__(self, **kwargs):
        self.props = kwargs
        self.prefix = None
        self.activatable = None
        self.css_classes = []

    def set_title(self, title):
        self.props["title"] = title

    def set_subtitle(self, subtitle):
        self.props["subtitle"] = subtitle

    def add_prefix(self, widget):
        self.prefix = widget

    def set_activatable_widget(self, widget):
        self.activatable = widget

    def add_css_class(self, css_class):
        self.css_classes.append(css_class)


def _copy_of(window, enc_type, suffix):
    return {
        ("luks-passphrase", "_label"): "Passphrase",
        ("luks-passphrase", "_description"): "You'll type it at every boot.",
        ("tpm2-luks", "_label"): "TPM",
        ("tpm2-luks", "_description"): "Unlocks automatically on this hardware.",
    }.get((enc_type, suffix), enc_type + suffix)


def _make_page(mod, *, has_tpm2, secure_boot_off=False, window=None):
    """A page built through its own __init__ with fake rows."""
    from unittest.mock import patch

    cls = mod.BootcDefaultEncryption
    obj = cls.__new__(cls)
    for child in (
        "btn_next",
        "page_header",
        "choices_group",
        "encryption_pass_entry",
        "encryption_pass_entry_confirm",
        "strength_label",
        "confirm_error_label",
    ):
        setattr(obj, child, MagicMock())
    obj.encryption_pass_entry.get_text.return_value = ""
    obj.encryption_pass_entry_confirm.get_text.return_value = ""
    with patch("bootc_installer.core.system.Systeminfo.has_tpm2",
               return_value=has_tpm2), \
            patch("bootc_installer.core.system.Systeminfo.secure_boot_off",
                  return_value=secure_boot_off), \
            patch.object(mod, "Adw", MagicMock(ActionRow=_FakeRow)), \
            patch.object(mod, "Gtk", MagicMock(CheckButton=_FakeCheck)), \
            patch.object(mod.copy_text, "encryption_text", _copy_of):
        cls.__init__(obj, window or MagicMock(), {}, "encryption", 0)
    return obj


class TestBootcDefaultEncryptionGetFinals(unittest.TestCase):
    def setUp(self):
        self.mod = _import_encryption_fresh()

    def _make_obj(self, *, selected, passphrase, has_tpm2=True):
        obj = self.mod.BootcDefaultEncryption.__new__(self.mod.BootcDefaultEncryption)
        obj.has_tpm2 = has_tpm2
        obj.offered_types = self.mod.offered_encryption_types(has_tpm2)
        obj.selected_type = selected
        obj.encryption_pass_entry = MagicMock()
        obj.encryption_pass_entry.get_text.return_value = passphrase
        return obj

    def test_get_finals_returns_disabled_payload_for_none(self):
        obj = self._make_obj(selected="none", passphrase="ignored")

        self.assertEqual(
            obj.get_finals(),
            {"encryption": {"use_encryption": False, "encryption_key": ""}},
        )

    def test_get_finals_tpm2_luks_passphrase(self):
        obj = self._make_obj(
            selected="tpm2-luks-passphrase",
            passphrase="correct horse battery staple",
        )

        self.assertEqual(
            obj.get_finals()["encryption"],
            {
                "use_encryption": True,
                "type": "tpm2-luks-passphrase",
                "encryption_key": "correct horse battery staple",
            },
        )

    def test_get_finals_luks_passphrase(self):
        obj = self._make_obj(selected="luks-passphrase", passphrase="hunter2")

        self.assertEqual(
            obj.get_finals()["encryption"],
            {
                "use_encryption": True,
                "type": "luks-passphrase",
                "encryption_key": "hunter2",
            },
        )

    def test_get_finals_tpm2_luks_has_no_passphrase(self):
        # The one type the old two switches could not produce.
        obj = self._make_obj(selected="tpm2-luks", passphrase="typed-then-left")

        self.assertEqual(
            obj.get_finals(),
            {"encryption": {"use_encryption": True, "type": "tpm2-luks",
                            "encryption_key": ""}},
        )

    def test_get_finals_never_writes_tpm2_without_a_tpm(self):
        # A stale selection of a type this machine does not offer is not
        # written: the recipe must not ask fisherman to enrol a missing TPM.
        obj = self._make_obj(selected="tpm2-luks-passphrase",
                             passphrase="hunter2", has_tpm2=False)

        self.assertEqual(obj.get_finals(),
                         {"encryption": {"use_encryption": False,
                                         "encryption_key": ""}})


class TestBootcDefaultEncryptionChoiceList(unittest.TestCase):
    """One list of radio rows from encryption-choices.json (#710).

    shared/tpm/README.md: TPM choices are offered only with a TPM 2.0. The
    two switches used to be visible and switchable everywhere.
    """

    def setUp(self):
        self.mod = _import_encryption_fresh()

    def test_default_type_is_the_strongest_that_keeps_a_passphrase(self):
        offered = self.mod.offered_encryption_types(True)
        self.assertEqual(self.mod.default_encryption_type(offered),
                         "tpm2-luks-passphrase")

    def test_default_type_without_a_tpm(self):
        offered = self.mod.offered_encryption_types(False)
        self.assertEqual(self.mod.default_encryption_type(offered),
                         "luks-passphrase")

    def test_with_secure_boot_off_a_plain_passphrase_is_preselected(self):
        obj = _make_page(self.mod, has_tpm2=True, secure_boot_off=True)

        self.assertEqual(obj.selected_type, "luks-passphrase")

    def test_with_secure_boot_off_the_tpm_rows_say_the_disk_is_open(self):
        obj = _make_page(self.mod, has_tpm2=True, secure_boot_off=True)

        subtitles = [c.args[0].props["subtitle"]
                     for c in obj.choices_group.add.call_args_list]
        self.assertEqual(
            ["anyone who has this computer" in s for s in subtitles],
            [False, False, True, True])

    def test_rows_follow_the_file_and_hide_tpm_choices_without_a_tpm(self):
        with_tpm = _make_page(self.mod, has_tpm2=True)
        without = _make_page(self.mod, has_tpm2=False)

        self.assertEqual(with_tpm.offered_types,
                         ["none", "luks-passphrase", "tpm2-luks",
                          "tpm2-luks-passphrase"])
        self.assertEqual(without.offered_types, ["none", "luks-passphrase"])
        self.assertEqual(list(without.choice_checks), without.offered_types)
        self.assertEqual(without.choices_group.add.call_count, 2)

    def test_each_row_shows_its_own_label_and_boot_description(self):
        obj = _make_page(self.mod, has_tpm2=True)

        rows = [c.args[0] for c in obj.choices_group.add.call_args_list]
        self.assertEqual(
            [(r.props["title"], r.props["subtitle"]) for r in rows[1:3]],
            [("Passphrase", "You'll type it at every boot."),
             ("TPM", "Unlocks automatically on this hardware.")])
        # no row keeps a switch or a second menu of types
        for row in rows:
            self.assertIsInstance(row.prefix, _FakeCheck)
            self.assertIs(row.activatable, row.prefix)

    def test_rows_are_one_radio_group_with_the_default_selected(self):
        obj = _make_page(self.mod, has_tpm2=True)

        checks = list(obj.choice_checks.values())
        anchor = checks[0]
        self.assertTrue(all(c.group is anchor for c in checks[1:]))
        self.assertEqual([t for t, c in obj.choice_checks.items() if c.get_active()],
                         ["tpm2-luks-passphrase"])
        self.assertEqual(obj.selected_type, "tpm2-luks-passphrase")

    def test_passphrase_inputs_follow_needs_passphrase(self):
        obj = _make_page(self.mod, has_tpm2=True)
        entries = (obj.encryption_pass_entry, obj.encryption_pass_entry_confirm)

        def last_sensitive():
            return [e.set_sensitive.call_args.args[0] for e in entries]

        self.assertEqual(last_sensitive(), [True, True])
        obj.choice_checks["tpm2-luks"].set_active(True)
        self.assertEqual(obj.selected_type, "tpm2-luks")
        self.assertEqual(last_sensitive(), [False, False])
        obj.choice_checks["none"].set_active(True)
        self.assertEqual(last_sensitive(), [False, False])
        obj.choice_checks["luks-passphrase"].set_active(True)
        self.assertEqual(last_sensitive(), [True, True])

    def test_next_waits_for_a_passphrase_only_when_the_choice_takes_one(self):
        obj = _make_page(self.mod, has_tpm2=True)
        self.assertEqual(obj.btn_next.set_sensitive.call_args.args, (False,))
        obj.choice_checks["tpm2-luks"].set_active(True)
        self.assertEqual(obj.btn_next.set_sensitive.call_args.args, (True,))
        obj.choice_checks["none"].set_active(True)
        self.assertEqual(obj.btn_next.set_sensitive.call_args.args, (True,))
        obj.choice_checks["luks-passphrase"].set_active(True)
        self.assertEqual(obj.btn_next.set_sensitive.call_args.args, (False,))

    def test_auto_advance_selects_no_encryption(self):
        obj = _make_page(self.mod, has_tpm2=True)

        obj.test_auto_advance()

        self.assertEqual(obj.selected_type, "none")
        obj.btn_next.emit.assert_called_once_with("clicked")

    def test_switching_to_none_or_tpm_only_clears_stale_errors(self):
        obj = _make_page(self.mod, has_tpm2=True)
        obj.encryption_pass_entry.get_text.return_value = "a"
        obj.encryption_pass_entry_confirm.get_text.return_value = "b"
        obj._BootcDefaultEncryption__on_password_changed()
        self.assertEqual(obj.btn_next.set_sensitive.call_args.args, (False,))

        for no_pass_type in ("none", "tpm2-luks"):
            with self.subTest(enc_type=no_pass_type):
                obj.encryption_pass_entry.get_text.return_value = "a"
                obj.encryption_pass_entry_confirm.get_text.return_value = "b"
                obj.choice_checks["luks-passphrase"].set_active(True)
                obj._BootcDefaultEncryption__on_password_changed()

                obj.encryption_pass_entry.reset_mock()
                obj.encryption_pass_entry_confirm.reset_mock()
                obj.strength_label.reset_mock()
                obj.confirm_error_label.reset_mock()
                obj.btn_next.reset_mock()

                obj.choice_checks[no_pass_type].set_active(True)

                obj.encryption_pass_entry.remove_css_class.assert_called_with("error")
                obj.encryption_pass_entry_confirm.remove_css_class.assert_called_with("error")
                self.assertEqual(obj.strength_label.set_visible.call_args.args, (False,))
                self.assertEqual(obj.confirm_error_label.set_visible.call_args.args, (False,))
                self.assertEqual(obj.confirm_error_label.set_text.call_args.args, ("",))
                self.assertEqual(obj.btn_next.set_sensitive.call_args.args, (True,))

                # Switching back to a passphrase type restores validation feedback.
                obj.choice_checks["luks-passphrase"].set_active(True)
                obj.encryption_pass_entry.add_css_class.assert_called_with("error")
                self.assertEqual(obj.strength_label.set_visible.call_args.args, (True,))
                self.assertEqual(obj.confirm_error_label.set_visible.call_args.args, (True,))
                self.assertEqual(obj.btn_next.set_sensitive.call_args.args, (False,))

    def test_empty_choices_shows_error_disables_passphrase_and_blocks_next(self):
        from unittest.mock import patch

        with patch.object(self.mod, "ENCRYPTION_CHOICES", []):
            obj = _make_page(self.mod, has_tpm2=True)

            self.assertEqual(obj.offered_types, [])
            self.assertIsNone(obj.selected_type)
            self.assertEqual(obj.choice_checks, {})
            self.assertEqual(obj.choices_group.add.call_count, 1)
            row = obj.choices_group.add.call_args.args[0]
            self.assertIsInstance(row, _FakeRow)
            self.assertIn("error", row.css_classes)
            self.assertTrue(row.props.get("title"))
            self.assertTrue(row.props.get("subtitle"))
            self.assertNotIsInstance(row.prefix, _FakeCheck)
            obj.encryption_pass_entry.set_sensitive.assert_called_with(False)
            obj.encryption_pass_entry_confirm.set_sensitive.assert_called_with(False)
            self.assertEqual(obj.btn_next.set_sensitive.call_args.args, (False,))

            obj.encryption_pass_entry.get_text.return_value = "Abcd1234!xyz"
            obj.encryption_pass_entry_confirm.get_text.return_value = "Abcd1234!xyz"
            obj._BootcDefaultEncryption__on_password_changed()
            self.assertEqual(obj.btn_next.set_sensitive.call_args.args, (False,))

            obj.test_auto_advance()
            obj.btn_next.emit.assert_not_called()

    def test_no_offered_types_without_tpm_shows_error_and_blocks_next(self):
        from unittest.mock import patch

        tpm_only = [
            {"type": "tpm2-luks", "encrypted": True,
             "needs_passphrase": False, "needs_tpm2": True}
        ]
        with patch.object(self.mod, "ENCRYPTION_CHOICES", tpm_only):
            obj = _make_page(self.mod, has_tpm2=False)

            self.assertEqual(obj.offered_types, [])
            self.assertIsNone(obj.selected_type)
            self.assertEqual(obj.choices_group.add.call_count, 1)
            row = obj.choices_group.add.call_args.args[0]
            self.assertIn("error", row.css_classes)
            obj.encryption_pass_entry.set_sensitive.assert_called_with(False)
            obj.encryption_pass_entry_confirm.set_sensitive.assert_called_with(False)
            self.assertEqual(obj.btn_next.set_sensitive.call_args.args, (False,))

    def test_default_type_falls_back_to_first_offered_without_none_or_passphrase(self):
        self.assertEqual(self.mod.default_encryption_type(["tpm2-luks"]), "tpm2-luks")
        self.assertIsNone(self.mod.default_encryption_type([]))

    def test_needs_passphrase_for_unknown_or_empty_is_true(self):
        from unittest.mock import patch

        self.assertTrue(self.mod.needs_passphrase_for(None))
        self.assertTrue(self.mod.needs_passphrase_for("unknown-type"))
        with patch.object(self.mod, "ENCRYPTION_CHOICES", []):
            self.assertTrue(self.mod.needs_passphrase_for("none"))
            self.assertTrue(self.mod.needs_passphrase_for(None))

    def test_invalid_or_missing_choices_file_sets_empty_choices(self):
        from unittest.mock import patch

        for exc in (FileNotFoundError("missing"), ValueError("bad json")):
            with self.subTest(exc=type(exc).__name__):
                with patch("bootc_shared.validate.load_choices", side_effect=exc):
                    mod = _import_encryption_fresh()
                    self.assertEqual(mod.ENCRYPTION_CHOICES, [])

    def test_blueprint_has_one_choice_group_and_no_switch_or_combo(self):
        blp = os.path.join(
            os.path.dirname(__file__), "..", "..",
            "bootc_installer", "gtk", "default-encryption.blp",
        )
        with open(blp, encoding="utf-8") as fh:
            text = "\n".join(line for line in fh if not line.lstrip().startswith("//"))
        self.assertIn("Adw.PreferencesGroup choices_group", text)
        self.assertNotIn("Switch", text)
        self.assertNotIn("ComboRow", text)

    def test_page_source_has_no_second_menu_of_types(self):
        src = os.path.join(
            os.path.dirname(__file__), "..", "..",
            "bootc_installer", "defaults", "encryption.py",
        )
        with open(src, encoding="utf-8") as fh:
            text = fh.read()
        self.assertNotIn("ComboRow", text)
        self.assertNotIn("Gtk.Switch", text)


class TestBootcDefaultEncryptionPasswordChanged(unittest.TestCase):
    def setUp(self):
        self.mod = _import_encryption_fresh()

    def _make_obj(self, password, confirm, *, selected="luks-passphrase"):
        obj = self.mod.BootcDefaultEncryption.__new__(self.mod.BootcDefaultEncryption)
        obj.encryption_pass_entry = MagicMock()
        obj.encryption_pass_entry.get_text.return_value = password
        obj.encryption_pass_entry_confirm = MagicMock()
        obj.encryption_pass_entry_confirm.get_text.return_value = confirm
        obj.strength_label = MagicMock()
        obj.confirm_error_label = MagicMock()
        obj.selected_type = selected
        obj.offered_types = self.mod.offered_encryption_types(True)
        obj.btn_next = MagicMock()
        obj.password_filled = False
        return obj

    def test_password_changed_hides_strength_label_for_empty_password(self):
        obj = self._make_obj("", "")

        obj._BootcDefaultEncryption__on_password_changed()

        self.assertFalse(obj.password_filled)
        obj.strength_label.set_visible.assert_called_once_with(False)
        obj.confirm_error_label.set_visible.assert_called_once_with(False)
        obj.encryption_pass_entry.remove_css_class.assert_called_once_with("error")
        obj.encryption_pass_entry_confirm.remove_css_class.assert_called_once_with("error")
        obj.btn_next.set_sensitive.assert_called_once_with(False)

    def test_password_changed_rejects_short_passphrase_and_explains_minimum(self):
        for short in ("a", "abc123", "1234567"):
            with self.subTest(short=short):
                obj = self._make_obj(short, short)

                obj._BootcDefaultEncryption__on_password_changed()

                self.assertFalse(obj.password_filled)
                obj.encryption_pass_entry.add_css_class.assert_called_once_with("error")
                obj.strength_label.set_text.assert_called_once_with(
                    "Passphrase must be at least 8 characters."
                )
                obj.strength_label.add_css_class.assert_called_once_with("error")
                obj.strength_label.set_visible.assert_called_once_with(True)
                obj.confirm_error_label.set_visible.assert_called_once_with(False)
                obj.btn_next.set_sensitive.assert_called_once_with(False)

    def test_password_changed_marks_eight_char_simple_password_as_weak_and_valid(self):
        obj = self._make_obj("abcdefgh", "abcdefgh")

        obj._BootcDefaultEncryption__on_password_changed()

        self.assertTrue(obj.password_filled)
        obj.encryption_pass_entry.remove_css_class.assert_called_once_with("error")
        obj.strength_label.set_text.assert_called_once_with(
            "Weak — make it longer or more complex"
        )
        obj.strength_label.add_css_class.assert_called_once_with("error")
        obj.strength_label.set_visible.assert_called_once_with(True)
        obj.encryption_pass_entry_confirm.remove_css_class.assert_called_once_with("error")
        obj.confirm_error_label.set_visible.assert_called_once_with(False)
        obj.btn_next.set_sensitive.assert_called_once_with(True)

    def test_password_changed_marks_medium_password_as_fair(self):
        obj = self._make_obj("Abcdefgh", "Abcdefgh")

        obj._BootcDefaultEncryption__on_password_changed()

        self.assertTrue(obj.password_filled)
        obj.strength_label.set_text.assert_called_once_with(
            "Fair — consider making it longer"
        )
        obj.strength_label.add_css_class.assert_called_once_with("warning")
        obj.strength_label.set_visible.assert_called_once_with(True)
        obj.btn_next.set_sensitive.assert_called_once_with(True)

    def test_password_changed_marks_long_complex_password_as_strong(self):
        obj = self._make_obj("Abcd1234!xyz", "Abcd1234!xyz")

        obj._BootcDefaultEncryption__on_password_changed()

        self.assertTrue(obj.password_filled)
        obj.strength_label.set_text.assert_called_once_with("Strong passphrase")
        obj.strength_label.add_css_class.assert_called_once_with("success")
        obj.strength_label.set_visible.assert_called_once_with(True)
        obj.btn_next.set_sensitive.assert_called_once_with(True)

    def test_password_changed_marks_nonmatching_confirmation_invalid_with_label(self):
        obj = self._make_obj("hunter20", "not-hunter20")

        obj._BootcDefaultEncryption__on_password_changed()

        self.assertFalse(obj.password_filled)
        obj.encryption_pass_entry_confirm.add_css_class.assert_called_once_with("error")
        obj.confirm_error_label.set_text.assert_called_once_with("The passwords do not match.")
        obj.confirm_error_label.set_visible.assert_called_once_with(True)
        obj.btn_next.set_sensitive.assert_called_once_with(False)

    def test_retranslate_updates_current_widgets_without_removed_rows(self):
        obj = self._make_obj("Abcd1234!xyz", "Abcd1234!xyz")
        obj.page_header = MagicMock()
        obj.encryption_pass_entry.set_title = MagicMock()
        obj.encryption_pass_entry_confirm.set_title = MagicMock()
        obj.btn_next.set_tooltip_text = MagicMock()

        obj.retranslate()

        self.assertEqual(obj.page_header.title, "Disk Encryption")
        obj.encryption_pass_entry.set_title.assert_called_once_with("Password")
        obj.encryption_pass_entry_confirm.set_title.assert_called_once_with("Confirm Password")
        obj.btn_next.set_tooltip_text.assert_called_once_with("Next")

    def test_retranslate_updates_confirm_mismatch_when_password_is_empty(self):
        obj = self._make_obj("", "mismatch")
        obj.page_header = MagicMock()
        obj.encryption_pass_entry.set_title = MagicMock()
        obj.encryption_pass_entry_confirm.set_title = MagicMock()
        obj.btn_next.set_tooltip_text = MagicMock()

        with patch.object(self.mod, "_", side_effect=lambda s: f"DE:{s}"):
            obj.retranslate()

        obj.confirm_error_label.set_text.assert_called_once_with(
            "DE:The passwords do not match."
        )

    def test_retranslate_updates_the_choices_error_row(self):
        obj = self._make_obj("", "")
        obj.page_header = MagicMock()
        obj.encryption_pass_entry.set_title = MagicMock()
        obj.encryption_pass_entry_confirm.set_title = MagicMock()
        obj.btn_next.set_tooltip_text = MagicMock()
        obj._choices_error_row = MagicMock()

        with patch.object(self.mod, "_", side_effect=lambda s: f"DE:{s}"):
            obj.retranslate()

        obj._choices_error_row.set_title.assert_called_once_with(
            "DE:Encryption options unavailable")
        obj._choices_error_row.set_subtitle.assert_called_once_with(
            "DE:The encryption configuration could not be loaded. Installation cannot continue.")

    def test_minimum_passphrase_length_constant_matches_threshold(self):
        self.assertEqual(self.mod.MIN_PASSPHRASE_LENGTH, 8)

    def test_password_changed_while_no_passphrase_selected_keeps_errors_cleared(self):
        for enc_type in ("none", "tpm2-luks"):
            with self.subTest(enc_type=enc_type):
                obj = self._make_obj("a", "b", selected=enc_type)

                obj._BootcDefaultEncryption__on_password_changed()

                self.assertFalse(obj.password_filled)
                obj.encryption_pass_entry.remove_css_class.assert_called_with("error")
                obj.encryption_pass_entry_confirm.remove_css_class.assert_called_with("error")
                obj.strength_label.set_visible.assert_called_with(False)
                obj.confirm_error_label.set_visible.assert_called_with(False)
                obj.btn_next.set_sensitive.assert_called_with(True)


if __name__ == "__main__":
    unittest.main()
