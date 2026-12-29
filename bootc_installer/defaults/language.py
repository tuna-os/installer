# language.py
#
# Copyright 2024 mirkobrombin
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

"""The language step. The selected locale goes into the recipe as
`locale` (#292): the Processor writes it, fisherman sets LANG in the
installed system. With no row selected the recipe has no `locale`, and the
image keeps its own. fisherman checks the name (`validate --partial`)."""

import unicodedata
from gettext import gettext as _
from gi.repository import Adw, Gtk
from bootc_installer.core.languages import all_languages, current_language
from bootc_installer.utils import i18n
from bootc_installer.utils.field_check import ChoiceCheck, drop_focus_inside

_DEFAULT_LOCALE = "en_US.UTF-8"


def _normalize_search(text: str) -> str:
    """Case-fold, strip accents/punctuation, and collapse whitespace."""
    decomposed = unicodedata.normalize("NFKD", (text or "").casefold())
    folded = "".join(ch for ch in decomposed if not unicodedata.combining(ch))
    cleaned = "".join(ch if ch.isalnum() else " " for ch in folded)
    return " ".join(cleaned.split())


def _compact_alnum(text: str) -> str:
    """Case-fold, strip accents, and keep only alphanumeric characters."""
    decomposed = unicodedata.normalize("NFKD", (text or "").casefold())
    folded = "".join(ch for ch in decomposed if not unicodedata.combining(ch))
    return "".join(ch for ch in folded if ch.isalnum())


def _strip_encoding(code: str) -> str:
    head, sep, modifier = (code or "").partition("@")
    return f"{head.split('.', 1)[0]}{sep}{modifier}"


@Gtk.Template(resource_path="/org/bootcinstaller/Installer/gtk/widget-language.ui")
class LanguageRow(Adw.ActionRow):
    __gtype_name__ = "LanguageRow"

    select_button = Gtk.Template.Child()
    suffix_bin = Gtk.Template.Child()

    def __init__(self, title, subtitle, selected_language, **kwargs):
        super().__init__(**kwargs)
        self.__title = title
        self.__subtitle = subtitle
        self.__selected_language = selected_language

        self.set_title(title)
        self.suffix_bin.set_label(subtitle)

        self.select_button.connect("toggled", self.__on_check_button_toggled)

    def __on_check_button_toggled(self, widget):
        # A radio group: the row that is switched off emits too.
        if hasattr(widget, "get_active") and not widget.get_active():
            return
        self.__selected_language["language_title"] = self.__title
        self.__selected_language["language_subtitle"] = self.__subtitle
        parent = self.get_parent()
        if parent is not None:
            parent.emit("selected-rows-changed")


@Gtk.Template(resource_path="/org/bootcinstaller/Installer/gtk/default-language.ui")
class BootcDefaultLanguage(Adw.Bin):
    __gtype_name__ = "BootcDefaultLanguage"

    page_header = Gtk.Template.Child()
    btn_next = Gtk.Template.Child()
    entry_search_language = Gtk.Template.Child()
    all_languages_group = Gtk.Template.Child()
    problem_label = Gtk.Template.Child()

    def __init__(self, window, distro_info, key, step, **kwargs):
        super().__init__(**kwargs)
        # Per page, made when the page is: not at import, before GTK is up.
        self.search_controller = Gtk.EventControllerKey.new()
        self.__window = window
        self.__distro_info = distro_info
        self.__key = key
        self.__step = step
        self.__language_rows = []
        self.delta = True
        # One dict per page: the rows write into it.
        self.selected_language = {"language_title": None, "language_subtitle": None}
        self.check = ChoiceCheck(window, "locale", self.problem_label,
                                 on_change=self.__language_verify)
        self.__generate_language_list_widgets()
        self.__row_order = {id(row): idx for idx, row in enumerate(self.__language_rows)}
        self.__search_query = ""
        self.__submit()
        self.__language_verify()

        # signals
        self.btn_next.connect("clicked", self.__window.next)
        self.all_languages_group.connect(
            "selected-rows-changed", self.__on_selection_changed
        )
        self.all_languages_group.connect("row-selected", self.__language_verify)
        self.all_languages_group.connect("row-activated", self.__language_verify)
        self.__window.carousel.connect("page-changed", self.__language_verify)

        self.search_controller.connect("key-released", self.__on_search_key_pressed)
        self.entry_search_language.add_controller(self.search_controller)
        self.entry_search_language.connect("search-changed", self.__on_search_key_pressed)
        if hasattr(self.all_languages_group, "set_sort_func"):
            self.all_languages_group.set_sort_func(self.__sort_rows)


    def on_shown(self, context=None):
        """Typing searches at once (#712)."""
        self.entry_search_language.grab_focus()

    def gen_deltas(self):
        for widget in self.__language_rows:
            self.all_languages_group.append(widget)


    def del_deltas(self):
        drop_focus_inside(self)
        self.all_languages_group.remove_all()

    def __submit(self, *args):
        """Ask fisherman about the selected locale."""
        code = self.selected_language["language_subtitle"]
        if code:
            self.check.submit({"locale": code})

    def __apply_language(self):
        code = self.selected_language.get("language_subtitle")
        if not code:
            return
        i18n.set_language(code)
        # GTK reads the direction from the locale once, at start.
        Gtk.Widget.set_default_direction(
            Gtk.TextDirection.RTL if i18n.is_rtl(code) else Gtk.TextDirection.LTR)
        retranslate = getattr(self.__window, "retranslate", None)
        if callable(retranslate):
            retranslate()
        else:
            self.retranslate()

    def retranslate(self):
        if getattr(self, "page_header", None) is not None:
            self.page_header.title = _("Language")
            self.page_header.subtitle = _("Select your language")
        if getattr(self, "entry_search_language", None) is not None:
            self.entry_search_language.set_placeholder_text(_("Search languages"))
        if getattr(self, "btn_next", None) is not None:
            self.btn_next.set_tooltip_text(_("Next"))

    def __on_selection_changed(self, *args):
        self.__apply_language()
        self.__submit()
        self.__language_verify()

    def __language_verify(self, *args):
        check = getattr(self, "check", None)
        ok = check is None or check.ok
        self.btn_next.set_sensitive(
            self.selected_language["language_subtitle"] is not None and ok)

    def __generate_language_list_widgets(self):
        entries = []
        for language_code, language_title in all_languages.items():
            language_row = LanguageRow(
                language_title, language_code, self.selected_language
            )

            if len(self.__language_rows) > 0:
                language_row.select_button.set_group(self.__language_rows[0].select_button)

            self.__language_rows.append(language_row)
            entries.append((language_row, language_title, language_code))

        if not entries:
            return

        wanted = current_language or _DEFAULT_LOCALE
        base_wanted = _strip_encoding(wanted)
        match = next((e for e in entries if e[2] == wanted), None)
        if match is None and base_wanted:
            match = next((e for e in entries if _strip_encoding(e[2]) == base_wanted), None)
        if match is None:
            default_base = _strip_encoding(_DEFAULT_LOCALE)
            match = next((e for e in entries if e[2] == _DEFAULT_LOCALE), None) or next(
                (e for e in entries if _strip_encoding(e[2]) == default_base), None
            )
        if match is None:
            match = entries[0]

        row, title, code = match
        row.select_button.set_active(True)
        self.selected_language["language_title"] = title
        self.selected_language["language_subtitle"] = code

    def test_auto_advance(self):
        """BOOTC_TEST and the demo tests: move on with what is selected
        now, which may be nothing (the image keeps its own value)."""
        self.__window.next()

    def get_finals(self):
        """`language` is the selected locale ("de_DE.UTF-8"): the recipe's
        `locale`. No key when no row is selected."""
        code = self.selected_language["language_subtitle"]
        return {"language": code} if code else {}

    def _row_match_rank(self, query, row):
        """Return `(tier, sub_rank)` when `row` matches `query`, else None."""
        raw_query = (query or "").strip()
        if not raw_query:
            return (0, 0)

        title = row.get_title() or ""
        code = row.suffix_bin.get_label() or ""
        base_code = _strip_encoding(code)

        # Locale-code queries like "de_DE", "fr_FR", "de_DE.UTF-8", or
        # "@cyrillic" match against the locale code instead of splitting on "_"
        # into short substrings that over-match unrelated names.
        if (
            not any(ch.isspace() for ch in raw_query)
            and any(ch in raw_query for ch in ("_", ".", "@"))
            and any(ch.isalnum() for ch in raw_query)
        ):
            q_cf = raw_query.casefold()
            code_cf = code.casefold()
            base_cf = base_code.casefold()
            q_compact = _compact_alnum(q_cf)
            code_compact = _compact_alnum(code_cf)
            base_compact = _compact_alnum(base_cf)
            matched = (
                q_cf in code_cf
                or q_cf in base_cf
                or (bool(q_compact) and q_compact in (base_compact, code_compact))
            )
            if not matched:
                return None
            if q_cf in (code_cf, base_cf) or (
                bool(q_compact) and q_compact in (base_compact, code_compact)
            ):
                return (0, 0)
            if code_cf.startswith(q_cf) or base_cf.startswith(q_cf):
                return (0, 1)
            return (1, 0)

        norm_keywords = _normalize_search(raw_query)
        if not norm_keywords:
            return (0, 0)

        norm_title = _normalize_search(title)
        norm_code = _normalize_search(code)
        norm_base = _normalize_search(base_code)
        search_text = f"{norm_title} {norm_code}"
        query_words = norm_keywords.split()
        if not all(word in search_text for word in query_words):
            return None

        if " — " in title:
            native_part, _, english_part = title.partition(" — ")
        else:
            native_part = english_part = title

        norm_native = _normalize_search(native_part)
        norm_english = _normalize_search(english_part)
        native_lang = _normalize_search(native_part.split("(", 1)[0])
        english_lang = _normalize_search(english_part.split("(", 1)[0])

        lang_part, _, rest_part = base_code.partition("_")
        country_part = rest_part.partition("@")[0]
        norm_lang = _normalize_search(lang_part)
        norm_country = _normalize_search(country_part)

        title_words = set(norm_title.split())
        code_words = set(norm_base.split())

        if norm_keywords in (norm_code, norm_base, norm_title, norm_native, norm_english):
            return (0, 0)
        if norm_keywords == norm_lang:
            return (0, 1 if norm_country == norm_keywords else 2)
        if norm_keywords in (native_lang, english_lang):
            return (0, 3)
        if norm_keywords == norm_country:
            return (1, 0)
        if norm_keywords in title_words or norm_keywords in code_words:
            return (1, 1)
        if (
            norm_native.startswith(norm_keywords)
            or norm_english.startswith(norm_keywords)
            or norm_title.startswith(norm_keywords)
            or norm_base.startswith(norm_keywords)
        ):
            return (2, 0)
        if any(word.startswith(norm_keywords) for word in title_words):
            return (2, 1)
        return (3, 0)

    def __row_sort_key(self, row):
        row_order = getattr(self, "_BootcDefaultLanguage__row_order", {})
        orig_idx = row_order.get(id(row), 0)
        search_query = getattr(self, "_BootcDefaultLanguage__search_query", "")
        if not search_query:
            return (0, 0, orig_idx)
        rank = self._row_match_rank(search_query, row)
        if rank is None:
            return (99, 0, orig_idx)
        return (rank[0], rank[1], orig_idx)

    def __sort_rows(self, row1, row2, *_args):
        k1 = self.__row_sort_key(row1)
        k2 = self.__row_sort_key(row2)
        return -1 if k1 < k2 else (1 if k1 > k2 else 0)

    def __on_search_key_pressed(self, *args):
        raw_query = self.entry_search_language.get_text() or ""
        self.__search_query = raw_query.strip()

        for row in self.all_languages_group:
            row.set_visible(self._row_match_rank(self.__search_query, row) is not None)
        if hasattr(self.all_languages_group, "invalidate_sort"):
            self.all_languages_group.invalidate_sort()
