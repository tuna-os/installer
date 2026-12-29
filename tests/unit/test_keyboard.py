"""Unit tests for defaults/keyboard.py pure logic."""

import importlib
import os
import sys
import types
import unittest
from types import SimpleNamespace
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
    gtk_mod.EventControllerKey = types.SimpleNamespace(new=lambda: MagicMock())
    gtk_mod.EventControllerFocus = types.SimpleNamespace(new=lambda: MagicMock())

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

    gio_mod = types.ModuleType("gi.repository.Gio")
    glib_mod = types.ModuleType("gi.repository.GLib")
    glib_mod.Variant = types.SimpleNamespace(
        new_string=lambda value: value,
        new_tuple=lambda *values: tuple(values),
        new_array=lambda _variant_type, values: list(values),
    )
    glib_mod.VariantType = lambda value: value

    for name, mod in [
        ("Gtk", gtk_mod),
        ("Adw", adw_mod),
        ("GObject", gobject_mod),
        ("Gio", gio_mod),
        ("GLib", glib_mod),
        ("Gdk", MagicMock()),
    ]:
        setattr(repo_mod, name, mod)
        sys.modules[f"gi.repository.{name}"] = mod

    gi_mod.repository = repo_mod
    gi_mod.require_version = lambda *args, **kwargs: None
    sys.modules["gi"] = gi_mod
    sys.modules["gi.repository"] = repo_mod


def _build_keymap_stub():
    keymaps_mod = types.ModuleType("bootc_installer.core.keymaps")

    class _KeyMaps:
        def __init__(self):
            self.list_all = {}

    keymaps_mod.KeyMaps = _KeyMaps
    sys.modules["bootc_installer.core.keymaps"] = keymaps_mod


def _import_keyboard_fresh():
    managed_modules = [
        "gi",
        "gi.repository",
        "gi.repository.Gtk",
        "gi.repository.Adw",
        "gi.repository.GObject",
        "gi.repository.Gio",
        "gi.repository.GLib",
        "gi.repository.Gdk",
        "bootc_installer.core.keymaps",
    ]
    originals = {name: sys.modules.get(name) for name in managed_modules}

    _build_gi_stubs()
    _build_keymap_stub()
    sys.modules.pop("bootc_installer.defaults.keyboard", None)
    import bootc_installer.defaults as defaults_pkg

    defaults_pkg.__dict__.pop("keyboard", None)

    try:
        return importlib.import_module("bootc_installer.defaults.keyboard")
    finally:
        for name, original in originals.items():
            if original is None:
                sys.modules.pop(name, None)
            else:
                sys.modules[name] = original


class TestBootcDefaultKeyboardGetFinals(unittest.TestCase):
    def setUp(self):
        self.mod = _import_keyboard_fresh()

    def test_get_finals_has_no_key_when_no_keyboard_is_selected(self):
        """No fallback layout: without a pick the image keeps its own
        keyboard (#292)."""
        obj = self.mod.BootcDefaultKeyboard.__new__(self.mod.BootcDefaultKeyboard)
        obj.selected_keyboard = []

        self.assertEqual(obj.get_finals(), {})

    def test_get_finals_returns_the_xkb_layout_and_variant(self):
        obj = self.mod.BootcDefaultKeyboard.__new__(self.mod.BootcDefaultKeyboard)
        obj.selected_keyboard = [{"layout": "de", "variant": "neo"}]

        self.assertEqual(obj.get_finals(), {"keyboard": {"layout": "de", "variant": "neo"}})

    def test_get_finals_leaves_an_empty_variant_out(self):
        obj = self.mod.BootcDefaultKeyboard.__new__(self.mod.BootcDefaultKeyboard)
        obj.selected_keyboard = [{"layout": "us", "variant": ""}]

        self.assertEqual(obj.get_finals(), {"keyboard": {"layout": "us"}})


class TestKeyboardRowToggle(unittest.TestCase):
    def setUp(self):
        self.mod = _import_keyboard_fresh()

    def _row(self, layout, variant, selected):
        row = self.mod.KeyboardRow.__new__(self.mod.KeyboardRow)
        row._KeyboardRow__layout = layout
        row._KeyboardRow__variant = variant
        row._KeyboardRow__selected_keyboard = selected
        row.get_parent = MagicMock(return_value=None)
        return row

    def test_a_pick_replaces_the_previous_one(self):
        selected = []
        us, de = self._row("us", "", selected), self._row("de", "neo", selected)
        on, off = MagicMock(), MagicMock()
        on.get_active.return_value, off.get_active.return_value = True, False
        us._KeyboardRow__on_check_button_toggled(on)
        de._KeyboardRow__on_check_button_toggled(on)
        us._KeyboardRow__on_check_button_toggled(off)
        self.assertEqual(selected, [{"layout": "de", "variant": "neo"}])


class TestBootcDefaultKeyboardLayoutArray(unittest.TestCase):
    def setUp(self):
        self.mod = _import_keyboard_fresh()

    def test_create_keyboard_layout_array_formats_variants_for_gsettings(self):
        obj = self.mod.BootcDefaultKeyboard.__new__(self.mod.BootcDefaultKeyboard)

        with patch.object(
            self.mod.GLib,
            "Variant",
            types.SimpleNamespace(
                new_string=lambda value: ("string", value),
                new_tuple=lambda *values: ("tuple", values),
            ),
        ):
            result = obj._BootcDefaultKeyboard__create_keyboard_layout_array(
                [
                    {"layout": "us", "model": "pc105", "variant": ""},
                    {"layout": "de", "model": "pc105", "variant": "neo"},
                ]
            )

        self.assertEqual(
            result,
            [
                ("tuple", (("string", "xkb"), ("string", "us"))),
                ("tuple", (("string", "xkb"), ("string", "de+neo"))),
            ],
        )


class TestBootcDefaultKeyboardWidgetGeneration(unittest.TestCase):
    def setUp(self):
        self.mod = _import_keyboard_fresh()

    def test_generate_keyboard_list_widgets_renames_czech_bksl_entry(self):
        obj = self.mod.BootcDefaultKeyboard.__new__(self.mod.BootcDefaultKeyboard)
        obj._BootcDefaultKeyboard__keymaps = SimpleNamespace(
            list_all={
                "Czechia": {
                    "cz-bksl": {
                        "display_name": "Czech (with <\\|> key)",
                        "xkb_layout": "cz",
                        "xkb_variant": "bksl",
                    }
                },
                "United States": {
                    "us": {
                        "display_name": "English (US)",
                        "xkb_layout": "us",
                        "xkb_variant": "",
                    }
                },
            }
        )

        created = []

        def _fake_keyboard_row(title, subtitle, layout, variant, key, selected_keyboard):
            created.append(
                {
                    "title": title,
                    "subtitle": subtitle,
                    "layout": layout,
                    "variant": variant,
                    "key": key,
                    "selected_keyboard": selected_keyboard,
                }
            )
            return created[-1]

        with patch.object(self.mod, "KeyboardRow", side_effect=_fake_keyboard_row):
            widgets = obj._BootcDefaultKeyboard__generate_keyboard_list_widgets([])

        self.assertEqual(len(widgets), 2)
        self.assertIn(
            {
                "title": "Czech (bksl)",
                "subtitle": "Czechia",
                "layout": "cz",
                "variant": "bksl",
                "key": "cz-bksl",
                "selected_keyboard": [],
            },
            created,
        )
        self.assertIn(
            {
                "title": "English (US)",
                "subtitle": "United States",
                "layout": "us",
                "variant": "",
                "key": "us",
                "selected_keyboard": [],
            },
            created,
        )


class TestBootcDefaultKeyboardDeltas(unittest.TestCase):
    def setUp(self):
        self.mod = _import_keyboard_fresh()

    def _make_obj(self):
        obj = self.mod.BootcDefaultKeyboard.__new__(self.mod.BootcDefaultKeyboard)
        obj._BootcDefaultKeyboard__keyboard_rows = [MagicMock(name="row1"), MagicMock(name="row2")]
        obj.all_keyboards_group = MagicMock()
        obj.entry_search_keyboard = MagicMock()
        obj.entry_test = MagicMock()
        obj.btn_next = MagicMock()
        obj.search_controller = MagicMock()
        obj.test_focus_controller = MagicMock()
        obj._BootcDefaultKeyboard__window = SimpleNamespace(carousel=MagicMock())
        return obj

    def test_gen_deltas_appends_rows_and_connects_nothing(self):
        """gen_deltas runs on each visit. It connected the Next handler
        each time, so a second visit moved two pages on one click."""
        obj = self._make_obj()

        obj.gen_deltas()
        obj.gen_deltas()

        self.assertEqual(obj.all_keyboards_group.append.call_count, 4)
        obj.btn_next.connect.assert_not_called()
        obj.entry_search_keyboard.add_controller.assert_not_called()
        obj.all_keyboards_group.connect.assert_not_called()

    def _init(self, environ):
        window = SimpleNamespace(carousel=MagicMock())
        rows = [SimpleNamespace(select_button=MagicMock()) for _ in range(3)]
        tmpl = {name: MagicMock() for name in (
            "btn_next", "entry_test", "entry_search_keyboard",
            "all_keyboards_group", "problem_label")}
        cls = self.mod.BootcDefaultKeyboard
        with patch.dict(os.environ, environ, clear=True), \
                patch.object(self.mod, "ChoiceCheck") as check, \
                patch.object(self.mod, "KeyMaps"), \
                patch.object(cls, "_BootcDefaultKeyboard__generate_keyboard_list_widgets",
                             return_value=rows), \
                patch.object(self.mod.Adw.Bin, "__init__", lambda self, **kw: None, create=True):
            obj = cls.__new__(cls)
            for name, value in tmpl.items():
                setattr(obj, name, value)
            obj.__init__(window, {}, "keyboard", {})
        return obj, window, rows, check

    def test_init_connects_each_handler_once_and_groups_the_rows(self):
        obj, window, rows, check = self._init({})
        obj.btn_next.connect.assert_called_once()
        self.assertEqual(obj.all_keyboards_group.connect.call_count, 3)
        window.carousel.connect.assert_called_once_with(
            "page-changed", obj._BootcDefaultKeyboard__keyboard_verify)
        obj.entry_search_keyboard.add_controller.assert_called_once_with(obj.search_controller)
        obj.entry_test.add_controller.assert_called_once_with(obj.test_focus_controller)
        obj.test_focus_controller.connect.assert_called_once_with(
            "enter", obj._BootcDefaultKeyboard__apply_layout)
        # One layout: the rows are one radio group.
        rows[0].select_button.set_group.assert_not_called()
        for row in rows[1:]:
            row.select_button.set_group.assert_called_once_with(rows[0].select_button)
        check.assert_called_once()
        self.assertEqual(check.call_args[0][1], "keyboard")

    def test_init_skips_apply_layout_hook_when_env_disables_xkb(self):
        obj, *_ = self._init({"VANILLA_NO_APPLY_XKB": "1"})
        obj.test_focus_controller.connect.assert_not_called()

    def test_del_deltas_removes_all_keyboard_rows(self):
        obj = self._make_obj()

        obj.del_deltas()

        obj.all_keyboards_group.remove_all.assert_called_once_with()


class TestBootcDefaultKeyboardSearchRanking(unittest.TestCase):
    def setUp(self):
        self.mod = _import_keyboard_fresh()

    def _make_row(self, title, subtitle, key, layout, variant=""):
        row = self.mod.KeyboardRow.__new__(self.mod.KeyboardRow)
        row._KeyboardRow__title = title
        row._KeyboardRow__subtitle = subtitle
        row._KeyboardRow__layout = layout
        row._KeyboardRow__variant = variant
        row._KeyboardRow__key = key
        row.get_title = MagicMock(return_value=title)
        row.get_subtitle = MagicMock(return_value=subtitle)
        row.suffix_bin = MagicMock()
        row.suffix_bin.get_label.return_value = key
        row.set_visible = MagicMock()
        return row

    def test_search_us_ranks_exact_us_ahead_of_abkhazian_russia(self):
        abkhaz = self._make_row("Abkhazian (Russia)", "Abkhazian", "ru+ab", "ru", "ab")
        us_intl = self._make_row("English (US, intl., with dead keys)", "English", "us+intl", "us", "intl")
        us_plain = self._make_row("English (US)", "English", "us", "us", "")
        de_row = self._make_row("German", "German", "de", "de", "")

        obj = self.mod.BootcDefaultKeyboard.__new__(self.mod.BootcDefaultKeyboard)
        obj._BootcDefaultKeyboard__keyboard_rows = [abkhaz, de_row, us_intl, us_plain]
        obj._BootcDefaultKeyboard__row_order = {
            id(r): i for i, r in enumerate([abkhaz, de_row, us_intl, us_plain])
        }
        obj._BootcDefaultKeyboard__search_query = ""
        obj.entry_search_keyboard = MagicMock()
        obj.entry_search_keyboard.get_text.return_value = "us"
        obj.all_keyboards_group = MagicMock()
        obj.all_keyboards_group.__iter__ = lambda _self: iter([abkhaz, de_row, us_intl, us_plain])

        getattr(obj, "_BootcDefaultKeyboard__on_search_key_pressed")()

        abkhaz.set_visible.assert_called_with(True)
        us_intl.set_visible.assert_called_with(True)
        us_plain.set_visible.assert_called_with(True)
        de_row.set_visible.assert_called_with(False)
        obj.all_keyboards_group.invalidate_sort.assert_called_once_with()

        ordered = sorted(
            [abkhaz, de_row, us_intl, us_plain],
            key=lambda r: obj._BootcDefaultKeyboard__row_sort_key(r),
        )
        self.assertEqual(ordered[:3], [us_plain, us_intl, abkhaz])
        self.assertIs(ordered[3], de_row)

    def test_clearing_search_restores_original_order(self):
        abkhaz = self._make_row("Abkhazian (Russia)", "Abkhazian", "ru+ab", "ru", "ab")
        us_plain = self._make_row("English (US)", "English", "us", "us", "")

        obj = self.mod.BootcDefaultKeyboard.__new__(self.mod.BootcDefaultKeyboard)
        obj._BootcDefaultKeyboard__keyboard_rows = [abkhaz, us_plain]
        obj._BootcDefaultKeyboard__row_order = {id(abkhaz): 0, id(us_plain): 1}
        obj._BootcDefaultKeyboard__search_query = "us"
        obj.entry_search_keyboard = MagicMock()
        obj.entry_search_keyboard.get_text.return_value = ""
        obj.all_keyboards_group = MagicMock()
        obj.all_keyboards_group.__iter__ = lambda _self: iter([abkhaz, us_plain])

        getattr(obj, "_BootcDefaultKeyboard__on_search_key_pressed")()

        abkhaz.set_visible.assert_called_with(True)
        us_plain.set_visible.assert_called_with(True)
        ordered = sorted(
            [us_plain, abkhaz],
            key=lambda r: obj._BootcDefaultKeyboard__row_sort_key(r),
        )
        self.assertEqual(ordered, [abkhaz, us_plain])

    def test_search_matches_multi_word_and_plus_separated_queries(self):
        us_intl = self._make_row(
            "English (US, intl., with dead keys)", "English", "us+intl", "us", "intl"
        )
        de_nodead = self._make_row("German (no dead keys)", "German", "de+nodeadkeys", "de", "nodeadkeys")

        obj = self.mod.BootcDefaultKeyboard.__new__(self.mod.BootcDefaultKeyboard)
        obj._BootcDefaultKeyboard__keyboard_rows = [us_intl, de_nodead]
        obj._BootcDefaultKeyboard__row_order = {id(us_intl): 0, id(de_nodead): 1}
        obj._BootcDefaultKeyboard__search_query = ""
        obj.entry_search_keyboard = MagicMock()
        obj.all_keyboards_group = MagicMock()
        obj.all_keyboards_group.__iter__ = lambda _self: iter([us_intl, de_nodead])

        for query, expected in (
            ("us intl", (True, False)),
            ("german dead", (False, True)),
        ):
            us_intl.set_visible.reset_mock()
            de_nodead.set_visible.reset_mock()
            obj.entry_search_keyboard.get_text.return_value = query
            getattr(obj, "_BootcDefaultKeyboard__on_search_key_pressed")()
            self.assertEqual(
                (us_intl.set_visible.call_args[0][0], de_nodead.set_visible.call_args[0][0]),
                expected,
                query,
            )


if __name__ == "__main__":
    unittest.main()
