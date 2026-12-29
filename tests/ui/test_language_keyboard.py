"""UI integration tests for language names, preselection, live i18n, and keyboard ranking."""

import gettext
import locale
import os
import struct
from unittest.mock import patch

from bootc_installer.utils import i18n
from tests.ui._real_window import page_by_key, pump, real_window, wait_for


def _write_mo(path, catalog):
    catalog = {"": "Content-Type: text/plain; charset=UTF-8\n", **catalog}
    keys = sorted(catalog)
    ids = [k.encode() for k in keys]
    strs = [catalog[k].encode() for k in keys]
    n = len(keys)
    id_table, str_table = 28, 28 + 8 * n
    offset = str_table + 8 * n
    index, blob = [], b""
    for chunk in ids + strs:
        index.append((len(chunk), offset + len(blob)))
        blob += chunk + b"\0"
    data = struct.pack("<Iiiiiii", 0x950412DE, 0, n, id_table, str_table, 0, 0)
    for length, where in index:
        data += struct.pack("<ii", length, where)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data + blob)


def test_language_page_shows_names_preselects_default_searches_and_switches_ui(tmp_path):
    # Here, not at the top: _real_window must pick the GTK version first.
    from gi.repository import Gtk

    _write_mo(
        tmp_path / "de" / "LC_MESSAGES" / f"{i18n.DOMAIN}.mo",
        {
            "Language": "Sprache",
            "Select your language": "Wählen Sie eine Sprache",
            "Search languages": "Sprachen durchsuchen",
            "Next": "Weiter",
            "Keyboard Layout": "Tastaturbelegung",
            "System": "SystemDE",
            "Device Name": "Gerätename",
            "Choose a unique name to identify this computer on your network.": "Netzwerkname wählen",
            "Data disk (/var) — optional": "Datenträger (/var) — optional",
        },
    )
    _write_mo(
        tmp_path / "ar" / "LC_MESSAGES" / f"{i18n.DOMAIN}.mo",
        {"Next": "التالي"},
    )
    before_domain = gettext.textdomain()
    before_gettext_dir = gettext.bindtextdomain(i18n.DOMAIN)
    before_locale_domain = locale.textdomain(None) if hasattr(locale, "textdomain") else None
    before_locale_dir = (
        locale.bindtextdomain(i18n.DOMAIN, None)
        if hasattr(locale, "bindtextdomain")
        else None
    )
    before_localedir = i18n._localedir
    before_lc_all = locale.setlocale(locale.LC_ALL)
    before_lang = os.environ.get("LANG")
    before_direction = Gtk.Widget.get_default_direction()
    with patch.dict(os.environ, {}, clear=False):
        os.environ.pop("LANGUAGE", None)
        try:
            i18n.bind(str(tmp_path))
            with patch("bootc_installer.defaults.language.current_language", ""):
                with real_window(tmp_path) as win:
                    lang_page = page_by_key(win, "language")
                    kbd_page = page_by_key(win, "keyboard")
                    disk_page = next(
                        (
                            w for w in win._BootcWindow__builder.widgets
                            if getattr(w, "_bootc_step_key", None) == "disk"
                        ),
                        None,
                    )
                    assert lang_page is not None
                    assert kbd_page is not None
                    assert disk_page is not None

                    # Default locale is preselected even when session_locale() is empty.
                    assert lang_page.selected_language["language_subtitle"] == "en_US.UTF-8"
                    assert lang_page.get_finals() == {"language": "en_US.UTF-8"}

                    lang_page.gen_deltas()
                    pump()

                    en_row = next(
                        r for r in lang_page._BootcDefaultLanguage__language_rows
                        if r._LanguageRow__subtitle == "en_US.UTF-8"
                    )
                    de_row = next(
                        r for r in lang_page._BootcDefaultLanguage__language_rows
                        if r._LanguageRow__subtitle == "de_DE.UTF-8"
                    )
                    cy_row = next(
                        r for r in lang_page._BootcDefaultLanguage__language_rows
                        if r._LanguageRow__subtitle == "cy_GB.UTF-8"
                    )

                    # Searching "de_DE" matches de_DE.UTF-8 and not unrelated rows like cy_GB.UTF-8.
                    lang_page.entry_search_language.set_text("de_DE")
                    wait_for(lambda: not cy_row.get_visible(), what="de_DE search to hide cy_GB")
                    assert de_row.get_visible()
                    assert not cy_row.get_visible()

                    # Searching "de" ranks German rows ahead of Welsh (cy_GB).
                    lang_page.entry_search_language.set_text("")
                    wait_for(
                        lambda: en_row.get_visible() and cy_row.get_visible(),
                        what="language search to reset",
                    )
                    lang_page.entry_search_language.set_text("de")
                    wait_for(
                        lambda: not en_row.get_visible() and cy_row.get_visible(),
                        what="de search to filter",
                    )
                    first_lang_row = lang_page.all_languages_group.get_row_at_index(0)
                    assert first_lang_row is not None
                    assert first_lang_row._LanguageRow__subtitle == "de_DE.UTF-8"

                    # Searching "German" finds de_DE.UTF-8 with both native and English names.
                    lang_page.entry_search_language.set_text("")
                    wait_for(lambda: en_row.get_visible(), what="language search to reset")
                    lang_page.entry_search_language.set_text("German")
                    wait_for(lambda: not en_row.get_visible(), what="language search to filter")
                    assert de_row.get_visible()
                    assert "Deutsch" in de_row.get_title()
                    assert "German" in de_row.get_title()

                    # Multi-word search across native and English names matches too.
                    lang_page.entry_search_language.set_text("")
                    wait_for(lambda: en_row.get_visible(), what="language search to reset")
                    lang_page.entry_search_language.set_text("deutsch german")
                    wait_for(
                        lambda: not en_row.get_visible(),
                        what="multi-word language search to filter",
                    )
                    assert de_row.get_visible()
                    assert not en_row.get_visible()

                    # Choosing de_DE.UTF-8 switches the visible UI text immediately without rewriting LANG.
                    de_row.select_button.set_active(True)
                    pump()
                    assert os.environ.get("LANG") == before_lang
                    assert lang_page.page_header.title == "Sprache"
                    assert lang_page.page_header.subtitle == "Wählen Sie eine Sprache"
                    assert lang_page.entry_search_language.get_placeholder_text() == "Sprachen durchsuchen"
                    assert win.btn_next.get_label() == "Weiter"
                    assert kbd_page.page_header.title == "Tastaturbelegung"
                    assert disk_page.group_system.get_title() == "SystemDE"
                    assert disk_page.group_device_name.get_title() == "Gerätename"
                    assert disk_page.group_device_name.get_description() == "Netzwerkname wählen"
                    assert disk_page.group_var_disk_option.get_title() == "Datenträger (/var) — optional"

                    # A right-to-left language mirrors the widgets that exist.
                    ar_row = next(
                        r for r in lang_page._BootcDefaultLanguage__language_rows
                        if r._LanguageRow__subtitle.startswith("ar_")
                    )
                    ar_row.select_button.set_active(True)
                    pump()
                    assert win.btn_next.get_direction() == Gtk.TextDirection.RTL
                    de_row.select_button.set_active(True)
                    pump()
                    assert win.btn_next.get_direction() == Gtk.TextDirection.LTR
        finally:
            Gtk.Widget.set_default_direction(before_direction)
            i18n._localedir = before_localedir
            gettext.bindtextdomain(i18n.DOMAIN, before_gettext_dir)
            gettext.textdomain(before_domain)
            if hasattr(locale, "bindtextdomain") and before_locale_dir:
                locale.bindtextdomain(i18n.DOMAIN, before_locale_dir)
            if hasattr(locale, "textdomain") and before_locale_domain:
                locale.textdomain(before_locale_domain)
            try:
                locale.setlocale(locale.LC_ALL, before_lc_all)
            except locale.Error:
                pass


def test_keyboard_search_us_lists_english_us_before_abkhazian(tmp_path):
    with real_window(tmp_path) as win:
        kbd_page = page_by_key(win, "keyboard")
        assert kbd_page is not None
        kbd_page.gen_deltas()
        pump()

        de_row = next(
            r for r in kbd_page._BootcDefaultKeyboard__keyboard_rows
            if r.suffix_bin.get_label() == "de"
        )
        kbd_page.entry_search_keyboard.set_text("us")
        wait_for(lambda: not de_row.get_visible(), what="keyboard search to filter")

        first_row = kbd_page.all_keyboards_group.get_row_at_index(0)
        assert first_row is not None
        assert first_row.get_visible()
        assert first_row.suffix_bin.get_label() == "us"
        assert first_row.get_title() == "English (US)"
