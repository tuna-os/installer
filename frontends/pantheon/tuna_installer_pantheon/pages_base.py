"""The helpers and base classes of the wizard pages (GTK4 + Granite 7).

Flow and recipe contract: ../AGENTS.md and shared/flow/. The page classes
that build on these are in pages_start, pages_setup and pages_run; pages.py
re-exports all four.
"""

import gi

gi.require_version("Gtk", "4.0")
from bootc_shared import validate as fisherman_validate  # noqa: E402
from gi.repository import GLib, Gtk  # noqa: E402

from . import core, ui  # noqa: E402
from .i18n import _  # noqa: E402

__all__ = [
    "ENCRYPTION_TYPES", "FILESYSTEMS", "Page", "RegionState", "SearchListPage",
    "_page_title", "_warn_row", "a11y_name", "encryption_text", "filesystem_label",
    "live_check", "password_entry", "problem_label", "show_problem",
    "toggle_reveal",
]

# The recipe's encryption types, in display order: fisherman's
# encryption-choices.json (core.ENCRYPTION_CHOICES), which
# tests/unit/test_encryption_choices.py holds to fisherman's own file. What
# each one is called is branding copy, never a literal here.
ENCRYPTION_TYPES = tuple(c["type"] for c in core.ENCRYPTION_CHOICES)

FILESYSTEMS = core.FILESYSTEMS


def live_check(on_result):
    """`fisherman validate --json --partial -` for one page: debounced, off
    the UI thread, answered on it (shared/recipe/README.md).

    On the daemon backend the same debounce drives fishermand's Validate
    and ConfigureTarget instead of the fisherman subprocess
    (core.daemon_live_runner)."""
    if core.backend() == "daemon":
        return fisherman_validate.LiveCheck(
            None, on_result, timeout_add=GLib.timeout_add,
            source_remove=GLib.source_remove, idle_add=GLib.idle_add,
            runner=core.daemon_live_runner())
    return fisherman_validate.LiveCheck(
        core.validate_argv(), on_result, timeout_add=GLib.timeout_add,
        source_remove=GLib.source_remove, idle_add=GLib.idle_add)


def problem_label():
    """The line under a field that shows fisherman's problem with it."""
    label = Gtk.Label(xalign=0, wrap=True)
    label.set_visible(False)
    label.add_css_class(ui.ERROR)
    return label


def show_problem(label, problem):
    """Show `problem` (or nothing) in `label`: the copy key
    validate_<code>, or fisherman's message for a code with no copy."""
    if problem is None:
        label.set_text("")
        label.set_visible(False)
        return
    label.set_text(fisherman_validate.render(problem, core.BRANDING.text))
    label.set_visible(True)


def toggle_reveal(entry, *_args):
    """Show or hide what a password entry holds; its icon follows."""
    shown = not entry.get_visibility()
    entry.set_visibility(shown)
    entry.set_icon_from_icon_name(
        Gtk.EntryIconPosition.SECONDARY,
        "view-conceal-symbolic" if shown else "view-reveal-symbolic")
    entry.set_icon_tooltip_text(Gtk.EntryIconPosition.SECONDARY,
                                _("Hide") if shown else _("Show"))


def password_entry():
    """A hidden entry with a reveal icon: the passphrase, the account
    password and their confirmations all use this one."""
    entry = Gtk.Entry(visibility=False, input_purpose=Gtk.InputPurpose.PASSWORD,
                      hexpand=True, width_chars=28, activates_default=True)
    entry.set_icon_from_icon_name(Gtk.EntryIconPosition.SECONDARY,
                                  "view-reveal-symbolic")
    entry.set_icon_activatable(Gtk.EntryIconPosition.SECONDARY, True)
    entry.set_icon_tooltip_text(Gtk.EntryIconPosition.SECONDARY, _("Show"))
    entry.connect("icon-press", toggle_reveal)
    return entry


def encryption_text(enc_type, suffix):
    """The copy line for an encryption type; suffix is _label or _description
    (shared/branding/README.md, "Encryption choices")."""
    return core.BRANDING.text("encryption_" + enc_type.replace("-", "_") + suffix)


def _page_title(text):
    """A page title: a Granite.HeaderLabel, level 2."""
    return ui.header_label(text, level=2)


def _warn_row(text, alert=False):
    """A warning icon and a wrapping line. The line is `row.label`.
    `alert` gives the row the ALERT accessible role (read out when shown)."""
    if alert:
        row = Gtk.Box(spacing=ui.SPACING_ITEM,
                      accessible_role=Gtk.AccessibleRole.ALERT)
    else:
        row = Gtk.Box(spacing=ui.SPACING_ITEM)
    row.append(Gtk.Image.new_from_icon_name("dialog-warning"))
    row.label = Gtk.Label(label=text, xalign=0, wrap=True, hexpand=True)
    row.append(row.label)
    return row


def filesystem_label(fs):
    """What a filesystem is called: its id, and for zfs the branding copy
    `filesystem_zfs_label`. fisherman accepts zfs only as experimental
    (the recipe's `experimental`), and the name says so."""
    if fs == "zfs":
        return core.BRANDING.text("filesystem_zfs_label") or fs
    return fs


class Page(Gtk.Box):
    """One wizard page: vertical box, 12px margin and spacing, knows if it
    can advance. `show_title` False lets a page draw its own heading."""

    title = ""
    show_title = True

    def __init__(self, win):
        super().__init__(orientation=Gtk.Orientation.VERTICAL,
                         spacing=ui.SPACING_SECTION)
        ui.set_margin(self, ui.MARGIN)
        self.win = win
        if self.title and self.show_title:
            self.append(_page_title(self.title))

    def can_continue(self):
        return True

    def on_enter(self):
        pass

    def should_show(self):
        """Whether the wizard stops here. Pages with nothing to say (an
        unneeded network check, a stable release's disclaimer) return
        False, and the window walks past them in both directions."""
        return True


def a11y_name(widget, name):
    """The accessible name for a widget (screens.yaml, "accessibility").
    Page roots and action buttons get the spec's exact names so the e2e
    harness can classify the page from its text."""
    widget.update_property([Gtk.AccessibleProperty.LABEL], [name])
    return widget


class RegionState:
    """The installed system's language, keyboard layout and time zone, as
    the three region pages pick them. "" means keep the image's own value
    (core.region_fields writes no key for it). The window owns one, and the
    identity page reads it; bare test doubles get an unshared one."""
    def __init__(self, locale="", keyboard_layout="", timezone="",
                 autologin=False, location_services=None):
        self.locale = locale
        self.keyboard_layout = keyboard_layout
        self.timezone = timezone
        self.autologin = autologin
        # None until the person touches the location switch: ConfigureTarget
        # only hears about location services when they changed it.
        self.location_services = location_services


class SearchListPage(Page):
    """A page that picks one value from a searchable list (language,
    keyboard, time zone). The SearchEntry filters the ListBox rows; one
    click selects. Blocking is false: a failed live apply shows a note,
    and the pick still reaches the target."""
    search_placeholder = ""
    a11y_page_name = ""
    a11y_search_name = ""

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, self.a11y_page_name)
        self.search = Gtk.SearchEntry()
        self.search.set_placeholder_text(self.search_placeholder)
        a11y_name(self.search, self.a11y_search_name)
        self.search.connect("search-changed", self._on_search)
        self.append(self.search)
        self.listbox = Gtk.ListBox()
        self.listbox.set_selection_mode(Gtk.SelectionMode.SINGLE)
        self.listbox.set_filter_func(self._filter)
        self.scroll = Gtk.ScrolledWindow(hexpand=True, vexpand=True)
        self.scroll.set_child(self.listbox)
        self.append(self.scroll)
        self.rows = {}
        # The list opens with the choice that applies when nobody picks one:
        # the session's value, or a row that says the image keeps its own.
        current = self.current()
        values = list(self.values())
        if current not in values:
            self._add_row("", _("Keep the image's setting"))
        for value in values:
            self._add_row(value, self.label_for(value))
        self.listbox.connect("row-selected", self._on_selected)
        self.note = _warn_row("")
        self.note.set_visible(False)
        self.append(self.note)
        self.live_problem = problem_label()
        self.append(self.live_problem)
        self.check = live_check(self._on_checked)
        self.listbox.select_row(self.rows[current if current in self.rows else ""])

    def _add_row(self, value, text):
        row = Gtk.ListBoxRow()
        row.value = value
        row.haystack = f"{value} {text}".casefold()
        label = Gtk.Label(label=text, xalign=0)
        ui.set_margin(label, ui.SPACING_ITEM)
        row.set_child(label)
        self.listbox.append(row)
        self.rows[value] = row

    def on_enter(self):
        """Bring the selected row into view, when the list has its size."""
        GLib.idle_add(self._show_selected)

    def _show_selected(self):
        row = self.listbox.get_selected_row()
        adjustment = self.scroll.get_vadjustment()
        if row is not None and adjustment is not None and row.get_mapped():
            found, bounds = row.compute_bounds(self.listbox)
            if found and bounds.get_height() > 1:
                adjustment.clamp_page(bounds.get_y(),
                                      bounds.get_y() + bounds.get_height())
        return False

    def label_for(self, value):
        """The text of a row; the value itself goes to the recipe."""
        return value

    def values(self):
        return []

    def current(self):
        return ""

    def pick(self, value):
        pass

    def keep(self):
        """Nothing picked: the image keeps its own value."""

    def fragment(self):
        return {}

    def _filter(self, row):
        needle = self.search.get_text().strip().casefold()
        return needle in getattr(row, "haystack", "")

    def _on_search(self, _entry):
        self.listbox.invalidate_filter()

    def _on_selected(self, _box, row):
        if row is not None and not row.value:
            self.keep()
        elif row is not None:
            self.pick(row.value)
        if row is not None:
            self.check.submit(self.fragment())
            self.win.refresh_nav()

    def _note(self, text):
        self.note.label.set_text(text)
        self.note.set_visible(bool(text))

    def selected(self):
        row = self.listbox.get_selected_row()
        return getattr(row, "value", "") if row is not None else ""

    def _on_checked(self, problems, error):
        show_problem(self.live_problem, (problems or [None])[0])
        refresh = getattr(self.win, "refresh_nav", None)
        if refresh is not None:
            refresh()
