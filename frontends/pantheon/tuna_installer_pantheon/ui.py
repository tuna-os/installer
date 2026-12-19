"""GTK4 + Granite 7 building blocks that every page and dialog shares.

This is the one module that imports Granite. A page asks it for a header
label, a placeholder or a message dialog, so that the Pantheon idioms
(pantheon-gui-spec: components/ and tokens/spacing.md) live in one place.

The target is Granite 7.x as the elementary runtime ships it (7.9), and the
code also runs on 7.4 (Ubuntu 24.04's gir1.2-granite-7.0), which is what the
CI and the tests have. So this module uses only API that both have, and
sets the CSS classes by name where 7.7+ has a `Granite.CssClass` constant.
"""

import os

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Granite", "7.0")
from gi.repository import Gdk, Gio, GLib, Granite, Gtk  # noqa: E402

# Pantheon is not an 8 px grid (tokens/spacing.md): 12 px from the window
# edge and between sections, 6 px between related controls.
SPACING_ITEM = 6
SPACING_SECTION = 12
MARGIN = 12

# Style classes by name (`Granite.CssClass.*` exists from Granite 7.7 on;
# the strings are the same on every 7.x).
SUGGESTED = "suggested-action"
DESTRUCTIVE = "destructive-action"
FLAT = "flat"
DIM = "dim-label"
CARD = "card"
ERROR = "error"
WARNING = "warning"
MONOSPACE = "monospace"
LINKED = "linked"
TITLE = {1: "title-1", 2: "title-2", 3: "title-3", 4: "title-4"}

_initialised = False


# The elementary stylesheet the Flatpak builds (flatpak/elementary-stylesheet.json).
# Granite.init() does not select a GTK theme, so on a host whose theme is not
# elementary's the app would be Adwaita with Granite widgets. elementary's own
# Videos does the same: it sets this theme only when the current one lacks the
# `io.elementary` prefix (pantheon-gui-spec reference/core-apps/videos.md).
STYLESHEET = "io.elementary.stylesheet.blueberry"
STYLESHEET_PREFIX = "io.elementary"


def stylesheet_installed(name=STYLESHEET, data_dirs=None):
    """Whether a GTK theme `name` is in the user or system data dirs."""
    if data_dirs is None:
        data_dirs = [GLib.get_user_data_dir(), *GLib.get_system_data_dirs()]
    return any(os.path.isdir(os.path.join(d, "themes", name)) for d in data_dirs)


# Matched against the lower-cased GTK theme name (never shown to the person).
HIGH_CONTRAST = "highcontrast"


def wants_stylesheet(theme_name, installed):
    """Whether to switch to the elementary stylesheet: the current theme is
    not elementary's, is not a high-contrast one (an accessibility choice the
    person made) and the stylesheet is there to select."""
    name = theme_name or ""
    return (installed and not name.startswith(STYLESHEET_PREFIX)
            and HIGH_CONTRAST not in name.lower())


def select_stylesheet():
    """Select the elementary stylesheet unless the system already has it."""
    settings = Gtk.Settings.get_default()
    if settings is not None and wants_stylesheet(
            settings.get_property("gtk-theme-name"), stylesheet_installed()):
        settings.set_property("gtk-theme-name", STYLESHEET)


def init():
    """Granite.init(): the system accent colour and the dark style follow the
    system, and select_stylesheet() gives a host without the elementary theme
    the Pantheon look. Call it once, after Gtk.init and before the first
    window."""
    global _initialised
    if not _initialised:
        select_stylesheet()
        Granite.init()
        _initialised = True


def box(orientation=Gtk.Orientation.VERTICAL, spacing=SPACING_ITEM, margin=0):
    """A Gtk.Box with the Pantheon spacing and an optional margin on all sides."""
    widget = Gtk.Box(orientation=orientation, spacing=spacing)
    if margin:
        set_margin(widget, margin)
    return widget


def set_margin(widget, margin=MARGIN):
    widget.set_margin_top(margin)
    widget.set_margin_bottom(margin)
    widget.set_margin_start(margin)
    widget.set_margin_end(margin)


def header_label(text, secondary=None, level=4):
    """Granite.HeaderLabel: a section header, with an optional dim line.

    `level` 1..4 maps to the `title-N` classes (the `size` property is 7.7+).
    """
    label = Granite.HeaderLabel(label=text)
    if secondary:
        label.set_property("secondary_text", secondary)
    # Granite 7.7+ puts `title-4` on the widget itself (its `size` default); a
    # second `title-N` would fight it in the stylesheet. Keep exactly one.
    had_default = label.has_css_class(TITLE[4])
    for css_class in TITLE.values():
        label.remove_css_class(css_class)
    if level != 4 or had_default:
        label.add_css_class(TITLE[level])
    label.set_halign(Gtk.Align.START)
    return label


def dim_label(text="", wrap=True, selectable=False):
    label = Gtk.Label(label=text, xalign=0, wrap=wrap, selectable=selectable)
    label.add_css_class(DIM)
    return label


def placeholder(title, description="", icon_name=None):
    """Granite.Placeholder: the welcome and the empty or end states."""
    widget = Granite.Placeholder(title=title)
    if description:
        widget.set_property("description", description)
    if icon_name:
        widget.set_property("icon", Gio.ThemedIcon.new(icon_name))
    widget.set_hexpand(True)
    widget.set_vexpand(True)
    return widget


def message_dialog(parent, primary, secondary, icon_name="dialog-question",
                   buttons=(), default=None, badge_icon=None):
    """A Granite.MessageDialog, modal on `parent`, not yet shown.

    `buttons` is a sequence of (label, response, style) with style one of
    None, SUGGESTED or DESTRUCTIVE, in the order they appear: the
    affirmative button last (HIG providing-feedback). `default` is the
    response that Enter activates; it defaults to the first button, so a
    destructive action is never the default. The caller connects `response`
    and destroys the dialog; this module never runs a nested loop.
    """
    dialog = Granite.MessageDialog.with_image_from_icon_name(
        primary, secondary, icon_name, Gtk.ButtonsType.NONE)
    if badge_icon:
        dialog.set_property("badge_icon", Gio.ThemedIcon.new(badge_icon))
    dialog.set_modal(True)
    if parent is not None:
        dialog.set_transient_for(parent)
    first = None
    for label, response, style in buttons:
        button = dialog.add_button(label, response)
        if style:
            button.add_css_class(style)
        if first is None:
            first = response
    dialog.set_default_response(default if default is not None else first)
    return dialog


def dialog_content(dialog):
    """The content area of a Granite.Dialog or Granite.MessageDialog
    (`custom_bin` of the latter)."""
    if isinstance(dialog, Granite.MessageDialog):
        return dialog.get_property("custom_bin")
    return dialog.get_content_area()


def icon_button(icon_name, tooltip, accel=None):
    """A flat, icon-only tool button with a sentence-case tooltip and, when
    given, its accelerator in the tooltip (header-bar-menus)."""
    button = Gtk.Button(icon_name=icon_name)
    button.add_css_class(FLAT)
    if accel:
        button.set_tooltip_markup(
            Granite.markup_accel_tooltip([accel], GLib.markup_escape_text(tooltip)))
    else:
        button.set_tooltip_text(tooltip)
    return button


def clipboard():
    """The default display's clipboard (GTK4 has no Gtk.Clipboard.get)."""
    return Gdk.Display.get_default().get_clipboard()
