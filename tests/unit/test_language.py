"""Unit tests for defaults/language.py pure logic."""

import importlib
import sys
import types
import unittest
from unittest.mock import MagicMock, patch


class _StubWidget:
    def __init__(self, *args, **kwargs):
        self._title = ""
        self._subtitle = ""
        self._label = ""
        self._visible = None
        self._active = False
        self.rows = []
        self._parent = None

    def connect(self, *args, **kwargs):
        pass

    def add_controller(self, controller):
        pass

    def set_title(self, value):
        self._title = value

    def get_title(self):
        return self._title

    def set_subtitle(self, value):
        self._subtitle = value

    def get_subtitle(self):
        return self._subtitle

    def set_label(self, value):
        self._label = value

    def get_label(self):
        return self._label

    def set_visible(self, value):
        self._visible = value

    def get_visible(self):
        return self._visible

    def set_group(self, value):
        self.group = value

    def set_active(self, value):
        self._active = value

    def get_active(self):
        return self._active

    def set_sensitive(self, value):
        self._sensitive = value

    def append(self, row):
        row._parent = self
        self.rows.append(row)

    def remove_all(self):
        self.rows.clear()

    def __iter__(self):
        return iter(self.rows)

    def emit(self, signal_name):
        self.last_signal = signal_name

    def get_parent(self):
        return self._parent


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
    gtk_mod.EventControllerKey = types.SimpleNamespace(new=lambda: _StubWidget())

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

    for name, mod in [("Gtk", gtk_mod), ("Adw", adw_mod)]:
        setattr(repo_mod, name, mod)
        sys.modules[f"gi.repository.{name}"] = mod

    gi_mod.repository = repo_mod
    gi_mod.require_version = lambda *a, **kw: None
    sys.modules["gi"] = gi_mod
    sys.modules["gi.repository"] = repo_mod


def _build_language_stubs():
    language_mod = types.ModuleType("bootc_installer.core.languages")
    language_mod.all_languages = {
        "en_US": "English (United States)",
        "it_IT": "Italiano",
        "pt_BR": "Português (Brasil)",
    }
    language_mod.current_language = "en_US"
    sys.modules["bootc_installer.core.languages"] = language_mod


def _import_language_fresh():
    managed_modules = [
        "gi",
        "gi.repository",
        "gi.repository.Gtk",
        "gi.repository.Adw",
        "bootc_installer.core.languages",
    ]
    originals = {name: sys.modules.get(name) for name in managed_modules}

    _build_gi_stubs()
    _build_language_stubs()
    sys.modules.pop("bootc_installer.defaults.language", None)
    import bootc_installer.defaults as defaults_pkg
    defaults_pkg.__dict__.pop("language", None)

    try:
        return importlib.import_module("bootc_installer.defaults.language")
    finally:
        for name, original in originals.items():
            if original is None:
                sys.modules.pop(name, None)
            else:
                sys.modules[name] = original


class TestLanguageRow(unittest.TestCase):
    def setUp(self):
        self.mod = _import_language_fresh()

    def test_on_check_button_toggled_updates_selected_language_and_emits_signal(self):
        selected_language = {"language_title": None, "language_subtitle": None}
        parent = MagicMock()
        row = self.mod.LanguageRow.__new__(self.mod.LanguageRow)
        setattr(row, "_LanguageRow__title", "English (United States)")
        setattr(row, "_LanguageRow__subtitle", "en_US")
        setattr(row, "_LanguageRow__selected_language", selected_language)
        row.get_parent = MagicMock(return_value=parent)

        getattr(row, "_LanguageRow__on_check_button_toggled")(MagicMock())

        self.assertEqual(
            selected_language,
            {
                "language_title": "English (United States)",
                "language_subtitle": "en_US",
            },
        )
        parent.emit.assert_called_once_with("selected-rows-changed")


class TestBootcDefaultLanguage(unittest.TestCase):
    def setUp(self):
        self.mod = _import_language_fresh()

    def test_gen_deltas_appends_all_language_rows(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        row_one = object()
        row_two = object()
        setattr(obj, "_BootcDefaultLanguage__language_rows", [row_one, row_two])
        obj.all_languages_group = MagicMock()

        obj.gen_deltas()

        obj.all_languages_group.append.assert_any_call(row_one)
        obj.all_languages_group.append.assert_any_call(row_two)

    def test_del_deltas_removes_all_rows(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        obj.all_languages_group = MagicMock()

        obj.del_deltas()

        obj.all_languages_group.remove_all.assert_called_once_with()

    def test_on_shown_focuses_the_search_field(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        obj.entry_search_language = MagicMock()

        obj.on_shown(None)

        obj.entry_search_language.grab_focus.assert_called_once_with()

    def test_language_verify_enables_next_when_language_is_selected(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        obj.selected_language = {
            "language_title": "Italiano",
            "language_subtitle": "it_IT",
        }
        obj.btn_next = MagicMock()

        getattr(obj, "_BootcDefaultLanguage__language_verify")()

        obj.btn_next.set_sensitive.assert_called_once_with(True)

    def test_language_verify_disables_next_when_language_is_not_selected(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        obj.selected_language = {
            "language_title": None,
            "language_subtitle": None,
        }
        obj.btn_next = MagicMock()

        getattr(obj, "_BootcDefaultLanguage__language_verify")()

        obj.btn_next.set_sensitive.assert_called_once_with(False)

    def test_generate_language_list_widgets_groups_rows_and_selects_current_language(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        setattr(obj, "_BootcDefaultLanguage__language_rows", [])
        obj.selected_language = {
            "language_title": None,
            "language_subtitle": None,
        }
        first_row = types.SimpleNamespace(select_button=MagicMock())
        second_row = types.SimpleNamespace(select_button=MagicMock())

        with patch.object(
            self.mod,
            "all_languages",
            {"en_US": "English (United States)", "it_IT": "Italiano"},
        ), patch.object(self.mod, "current_language", "it_IT"), patch.object(
            self.mod,
            "LanguageRow",
            side_effect=[first_row, second_row],
        ):
            getattr(obj, "_BootcDefaultLanguage__generate_language_list_widgets")()

        self.assertEqual(len(getattr(obj, "_BootcDefaultLanguage__language_rows")), 2)
        first_row.select_button.set_group.assert_not_called()
        second_row.select_button.set_group.assert_called_once_with(first_row.select_button)
        second_row.select_button.set_active.assert_called_once_with(True)
        self.assertEqual(
            obj.selected_language,
            {"language_title": "Italiano", "language_subtitle": "it_IT"},
        )

    def test_get_finals_returns_selected_language_code(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        obj.selected_language = {
            "language_title": "Português (Brasil)",
            "language_subtitle": "pt_BR",
        }

        result = obj.get_finals()

        self.assertEqual(result, {"language": "pt_BR"})

    def test_search_key_pressed_filters_by_sanitized_title_and_code(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        obj.entry_search_language = MagicMock()
        obj.entry_search_language.get_text.return_value = "english united!"

        row_one = MagicMock()
        row_one.get_title.return_value = "English (United States)"
        row_one.suffix_bin.get_label.return_value = "en_US"

        row_two = MagicMock()
        row_two.get_title.return_value = "Italiano"
        row_two.suffix_bin.get_label.return_value = "it_IT"

        obj.all_languages_group = [row_one, row_two]

        getattr(obj, "_BootcDefaultLanguage__on_search_key_pressed")()

        row_one.set_visible.assert_called_once_with(True)
        row_two.set_visible.assert_called_once_with(False)

    def test_generate_language_list_widgets_falls_back_to_en_us_when_current_is_empty(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        setattr(obj, "_BootcDefaultLanguage__language_rows", [])
        obj.selected_language = {"language_title": None, "language_subtitle": None}
        de_row = types.SimpleNamespace(select_button=MagicMock(), _LanguageRow__subtitle="de_DE.UTF-8",
                                       _LanguageRow__title="Deutsch (Deutschland) — German (Germany)")
        en_row = types.SimpleNamespace(select_button=MagicMock(), _LanguageRow__subtitle="en_US.UTF-8",
                                       _LanguageRow__title="English (United States)")

        with patch.object(
            self.mod,
            "all_languages",
            {
                "de_DE.UTF-8": "Deutsch (Deutschland) — German (Germany)",
                "en_US.UTF-8": "English (United States)",
            },
        ), patch.object(self.mod, "current_language", ""), patch.object(
            self.mod,
            "LanguageRow",
            side_effect=[de_row, en_row],
        ):
            getattr(obj, "_BootcDefaultLanguage__generate_language_list_widgets")()

        en_row.select_button.set_active.assert_called_once_with(True)
        self.assertEqual(obj.selected_language["language_subtitle"], "en_US.UTF-8")

    def test_search_matches_english_native_accents_and_non_latin(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        obj.entry_search_language = MagicMock()

        de_row = MagicMock()
        de_row.get_title.return_value = "Deutsch (Deutschland) — German (Germany)"
        de_row.suffix_bin.get_label.return_value = "de_DE.UTF-8"

        fr_row = MagicMock()
        fr_row.get_title.return_value = "Français (France) — French (France)"
        fr_row.suffix_bin.get_label.return_value = "fr_FR.UTF-8"

        ja_row = MagicMock()
        ja_row.get_title.return_value = "日本語 (日本) — Japanese (Japan)"
        ja_row.suffix_bin.get_label.return_value = "ja_JP.UTF-8"

        obj.all_languages_group = [de_row, fr_row, ja_row]

        for query, expected in (
            ("German", (True, False, False)),
            ("Deutsch", (True, False, False)),
            ("deutsch german", (True, False, False)),
            ("deutschland german", (True, False, False)),
            ("francais", (False, True, False)),
            ("Français", (False, True, False)),
            ("french france", (False, True, False)),
            ("de_de", (True, False, False)),
            ("日本語", (False, False, True)),
        ):
            for row in (de_row, fr_row, ja_row):
                row.set_visible.reset_mock()
            obj.entry_search_language.get_text.return_value = query
            getattr(obj, "_BootcDefaultLanguage__on_search_key_pressed")()
            self.assertEqual(
                (
                    de_row.set_visible.call_args[0][0],
                    fr_row.set_visible.call_args[0][0],
                    ja_row.set_visible.call_args[0][0],
                ),
                expected,
                query,
            )

    def test_on_selection_changed_applies_i18n_and_retranslates_window(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        obj.selected_language = {
            "language_title": "Deutsch (Deutschland) — German (Germany)",
            "language_subtitle": "de_DE.UTF-8",
        }
        obj.btn_next = MagicMock()
        obj.check = MagicMock(ok=True)
        obj._BootcDefaultLanguage__window = MagicMock()

        with patch.object(self.mod.i18n, "set_language") as set_lang, \
                patch.object(self.mod, "Gtk"):
            getattr(obj, "_BootcDefaultLanguage__on_selection_changed")()

        set_lang.assert_called_once_with("de_DE.UTF-8")
        obj._BootcDefaultLanguage__window.retranslate.assert_called_once_with()

    def test_selecting_a_language_sets_the_text_direction(self):
        for code, rtl in (("ar_EG.UTF-8", True), ("he_IL.UTF-8", True), ("de_DE.UTF-8", False)):
            with self.subTest(code=code):
                obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
                obj.selected_language = {"language_title": "x", "language_subtitle": code}
                obj._BootcDefaultLanguage__window = MagicMock()
                gtk = MagicMock()
                with patch.object(self.mod.i18n, "set_language"), patch.object(self.mod, "Gtk", gtk):
                    getattr(obj, "_BootcDefaultLanguage__apply_language")()
                direction = gtk.TextDirection.RTL if rtl else gtk.TextDirection.LTR
                gtk.Widget.set_default_direction.assert_called_once_with(direction)

    def _make_row(self, title, code):
        row = MagicMock()
        row.get_title.return_value = title
        row.suffix_bin.get_label.return_value = code
        row.set_visible = MagicMock()
        return row

    def test_locale_code_search_does_not_overmatch_unrelated_rows(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        obj.entry_search_language = MagicMock()

        cy_row = self._make_row(
            "Cymraeg (Y Deyrnas Unedig) — Welsh (United Kingdom)", "cy_GB.UTF-8"
        )
        da_row = self._make_row("Dansk (Danmark) — Danish (Denmark)", "da_DK.UTF-8")
        fy_row = self._make_row(
            "Frysk (Nederlân) — Western Frisian (Netherlands)", "fy_NL.UTF-8"
        )
        de_ch_row = self._make_row(
            "Deutsch (Schweiz) — German (Switzerland)", "de_CH.UTF-8"
        )
        de_de_row = self._make_row(
            "Deutsch (Deutschland) — German (Germany)", "de_DE.UTF-8"
        )
        fr_fr_row = self._make_row("Français (France) — French (France)", "fr_FR.UTF-8")

        rows = [cy_row, da_row, fy_row, de_ch_row, de_de_row, fr_fr_row]
        obj._BootcDefaultLanguage__language_rows = rows
        obj._BootcDefaultLanguage__row_order = {id(r): i for i, r in enumerate(rows)}
        obj._BootcDefaultLanguage__search_query = ""
        obj.all_languages_group = MagicMock()
        obj.all_languages_group.__iter__ = lambda _self: iter(rows)

        obj.entry_search_language.get_text.return_value = "de_DE"
        getattr(obj, "_BootcDefaultLanguage__on_search_key_pressed")()

        self.assertEqual(
            [r.set_visible.call_args[0][0] for r in rows],
            [False, False, False, False, True, False],
        )

        for r in rows:
            r.set_visible.reset_mock()
        obj.entry_search_language.get_text.return_value = "fr_FR"
        getattr(obj, "_BootcDefaultLanguage__on_search_key_pressed")()

        self.assertEqual(
            [r.set_visible.call_args[0][0] for r in rows],
            [False, False, False, False, False, True],
        )

    def test_search_ranks_exact_matches_first_and_clearing_restores_order(self):
        obj = self.mod.BootcDefaultLanguage.__new__(self.mod.BootcDefaultLanguage)
        obj.entry_search_language = MagicMock()

        cy_row = self._make_row(
            "Cymraeg (Y Deyrnas Unedig) — Welsh (United Kingdom)", "cy_GB.UTF-8"
        )
        da_row = self._make_row("Dansk (Danmark) — Danish (Denmark)", "da_DK.UTF-8")
        id_row = self._make_row(
            "Bahasa Indonesia (Indonesia) — Indonesian (Indonesia)", "id_ID.UTF-8"
        )
        de_ch_row = self._make_row(
            "Deutsch (Schweiz) — German (Switzerland)", "de_CH.UTF-8"
        )
        de_de_row = self._make_row(
            "Deutsch (Deutschland) — German (Germany)", "de_DE.UTF-8"
        )
        en_us_row = self._make_row("English (United States)", "en_US.UTF-8")
        ru_row = self._make_row("Русский (Россия) — Russian (Russia)", "ru_RU.UTF-8")

        rows = [id_row, cy_row, da_row, de_ch_row, de_de_row, ru_row, en_us_row]
        obj._BootcDefaultLanguage__language_rows = rows
        obj._BootcDefaultLanguage__row_order = {id(r): i for i, r in enumerate(rows)}
        obj._BootcDefaultLanguage__search_query = ""
        obj.all_languages_group = MagicMock()
        obj.all_languages_group.__iter__ = lambda _self: iter(rows)

        obj.entry_search_language.get_text.return_value = "de"
        getattr(obj, "_BootcDefaultLanguage__on_search_key_pressed")()
        obj.all_languages_group.invalidate_sort.assert_called()

        ordered_de = sorted(
            [id_row, cy_row, da_row, de_ch_row, de_de_row],
            key=lambda r: obj._BootcDefaultLanguage__row_sort_key(r),
        )
        self.assertEqual(ordered_de[:2], [de_de_row, de_ch_row])

        obj.entry_search_language.get_text.return_value = "us"
        getattr(obj, "_BootcDefaultLanguage__on_search_key_pressed")()
        ordered_us = sorted(
            [ru_row, en_us_row],
            key=lambda r: obj._BootcDefaultLanguage__row_sort_key(r),
        )
        self.assertEqual(ordered_us, [en_us_row, ru_row])

        obj.entry_search_language.get_text.return_value = ""
        getattr(obj, "_BootcDefaultLanguage__on_search_key_pressed")()
        restored = sorted(
            list(reversed(rows)),
            key=lambda r: obj._BootcDefaultLanguage__row_sort_key(r),
        )
        self.assertEqual(restored, rows)


if __name__ == "__main__":
    unittest.main()
