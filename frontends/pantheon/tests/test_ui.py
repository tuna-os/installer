"""The Pantheon look: the Granite helpers of ui.py, and what no source may do.

pantheon-gui-spec: components/ (Granite widgets), tokens/spacing.md (12 px and
6 px), skills/header-bar-menus (a header bar, no hamburger).
"""

import pathlib
import re

import gi
import gtkutil
import pytest

gi.require_version("Gtk", "4.0")
gi.require_version("Granite", "7.0")
from gi.repository import Granite, Gtk  # noqa: E402

from tuna_installer_pantheon import app, ui  # noqa: E402

PACKAGE = pathlib.Path(__file__).resolve().parents[1] / "tuna_installer_pantheon"
SOURCES = sorted(PACKAGE.glob("*.py"))


def test_granite_7_typelib_really_loads():
    """Fails, not skips, when gir1.2-granite-7.0 is missing: CI installs it, and a
    run without it would otherwise test nothing of this frontend."""
    assert Granite.HeaderLabel is not None
    assert Granite.Placeholder is not None
    assert Granite.MessageDialog is not None
    assert Gtk.get_major_version() == 4


def test_gtk_is_really_initialised():
    from gi.repository import Gdk
    assert Gdk.Display.get_default() is not None, "run the tests under xvfb-run"


def test_spacing_is_6_and_12():
    assert ui.SPACING_ITEM == 6
    assert ui.SPACING_SECTION == 12
    assert ui.MARGIN == 12


def test_box_uses_the_spacing_and_margin():
    widget = ui.box(spacing=ui.SPACING_SECTION, margin=ui.MARGIN)
    assert widget.get_spacing() == 12
    assert widget.get_margin_top() == widget.get_margin_start() == 12


def test_header_label_is_a_granite_header_label():
    label = ui.header_label("Disk", secondary="Pick one.", level=2)
    assert isinstance(label, Granite.HeaderLabel)
    assert label.get_property("label") == "Disk"
    assert label.get_property("secondary_text") == "Pick one."
    assert label.has_css_class("title-2")


def test_placeholder_is_a_granite_placeholder():
    widget = ui.placeholder("Done", "All set.", "emblem-default")
    assert isinstance(widget, Granite.Placeholder)
    assert widget.get_property("title") == "Done"
    assert widget.get_property("description") == "All set."


def _buttons(dialog):
    return [(b.get_label(), b) for b in gtkutil.buttons(dialog)]


def test_message_dialog_orders_buttons_and_never_defaults_to_the_destructive_one():
    dialog = ui.message_dialog(
        None, "Erase the disk?", "Everything on it is lost.", "dialog-warning",
        buttons=[("Keep Disk", Gtk.ResponseType.CANCEL, None),
                 ("Erase Disk", Gtk.ResponseType.ACCEPT, ui.DESTRUCTIVE)])
    try:
        assert isinstance(dialog, Granite.MessageDialog)
        labels = [label for label, _b in _buttons(dialog)]
        assert labels.index("Keep Disk") < labels.index("Erase Disk")
        erase = dict(_buttons(dialog))["Erase Disk"]
        assert erase.has_css_class("destructive-action")
        assert dialog.get_widget_for_response(Gtk.ResponseType.CANCEL) is not None
        # The default is the first (safe) button.
        default = dialog.get_default_widget()
        assert default is not erase
    finally:
        dialog.destroy()


def test_message_dialog_suggested_style():
    dialog = ui.message_dialog(
        None, "Start the install?", "It takes a while.", "dialog-question",
        buttons=[("Cancel", Gtk.ResponseType.CANCEL, None),
                 ("Install", Gtk.ResponseType.ACCEPT, ui.SUGGESTED)])
    try:
        assert dict(_buttons(dialog))["Install"].has_css_class("suggested-action")
    finally:
        dialog.destroy()


def test_icon_button_is_flat_with_a_tooltip():
    button = ui.icon_button("edit-copy-symbolic", "Copy the key")
    assert button.has_css_class("flat")
    assert button.get_tooltip_text() == "Copy the key"


# ─── what the sources may not contain ────────────────────────────────────────

FORBIDDEN = {
    "a hex colour (use style classes, tokens/palette.md)": re.compile(r"#[0-9a-fA-F]{6}\b"),
    "a GTK3 style class constant": re.compile(r"Gtk\.STYLE_CLASS_|Granite\.STYLE_CLASS_"),
    "show_all (GTK3)": re.compile(r"\.show_all\s*\("),
    "no_show_all (GTK3)": re.compile(r"no_show_all"),
    "get_style_context (GTK3)": re.compile(r"get_style_context\s*\("),
    "dialog.run() (GTK3)": re.compile(r"(?<![\w.])(self\.)?\w*(dialog|dlg)\w*\.run\s*\(\s*\)"),
    "a hamburger or view-more menu icon": re.compile(
        r"view-more|open-menu-hamburger|application-menu|view-list-bullet"),
    "libhandy or Granite.Widgets": re.compile(r"\bHdy\b|Granite\.Widgets"),
    "a GTK3 namespace": re.compile(r"""require_version\(\s*["']Gtk["'],\s*["']3"""),
}


@pytest.mark.parametrize("path", SOURCES, ids=lambda p: p.name)
def test_source_has_no_gtk3_or_hardcoded_look(path):
    text = path.read_text(encoding="utf-8")
    hits = [what for what, pattern in FORBIDDEN.items() if pattern.search(text)]
    assert hits == [], f"{path.name} has {hits}"


def test_no_trawl_line_or_brand_drawing_is_left():
    assert not (PACKAGE / "trawlline.py").exists()
    for path in SOURCES:
        assert "TrawlLine" not in path.read_text(encoding="utf-8"), path.name


def test_the_window_has_a_header_bar_and_no_menu_button():
    win = app.InstallerWindow(None)
    try:
        assert isinstance(win.get_titlebar(), Gtk.HeaderBar)
        menus = [w for w in gtkutil.walk(win.get_titlebar()) if isinstance(w, Gtk.MenuButton)]
        menus += [w for w in gtkutil.walk(win.get_child()) if isinstance(w, Gtk.MenuButton)]
        assert menus == [], "the installer has no settings to reach: no menu button"
    finally:
        win.destroy()


def test_a_header_label_has_one_title_class():
    """Granite 7.7+ puts `title-4` on the widget; a second title-N would fight it."""
    for level in (1, 2, 3):
        classes = [c for c in ui.header_label("Heading", level=level).get_css_classes()
                   if c.startswith("title-")]
        assert classes == [f"title-{level}"], (level, classes)
    assert len([c for c in ui.header_label("Heading").get_css_classes()
                if c.startswith("title-")]) <= 1


def test_stylesheet_is_selected_only_when_it_is_missing_and_installed():
    assert ui.wants_stylesheet("Adwaita", True)
    assert not ui.wants_stylesheet("Adwaita", False)
    assert not ui.wants_stylesheet("io.elementary.stylesheet.orange", True)
    assert not ui.wants_stylesheet("HighContrast", True)
    assert ui.wants_stylesheet(None, True)


def test_stylesheet_installed_looks_in_data_dirs(tmp_path):
    (tmp_path / "themes" / ui.STYLESHEET).mkdir(parents=True)
    assert ui.stylesheet_installed(data_dirs=[str(tmp_path)])
    assert not ui.stylesheet_installed(data_dirs=[str(tmp_path / "none")])
