"""Optional product artwork for GTK4; keep the unbranded layout on failure."""

import gi
from bootc_shared import branding

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import Gdk, GdkPixbuf, GLib, Gtk  # noqa: E402


def logo_source(value, in_flatpak):
    """(kind, value) of a logo spec: bootc_shared.branding.logo_source,
    which GNOME also uses (shared/branding/fixtures/logo-paths.json)."""
    return branding.logo_source(value, in_flatpak)


def load_logo(value, in_flatpak, size=96):
    """Decode a bounded logo; missing files/icons and invalid artwork are optional.

    Resources belong to the application, themed icons to its active theme, and
    absolute /usr or /etc files to the host when sandboxed. Never fetch URLs.
    A file or a resource gives a GdkPixbuf; a themed icon gives the
    Gdk.Paintable of the theme (None when the theme has no such icon).
    """
    kind, value = logo_source(value, in_flatpak)
    try:
        if kind == "resource":
            return GdkPixbuf.Pixbuf.new_from_resource_at_scale(
                value, size, size, True)
        if kind == "file":
            return GdkPixbuf.Pixbuf.new_from_file_at_scale(value, size, size, True)
        if kind == "theme":
            display = Gdk.Display.get_default()
            if display is None:
                return None
            theme = Gtk.IconTheme.get_for_display(display)
            if theme.has_icon(value):
                return theme.lookup_icon(
                    value, None, size, 1, Gtk.TextDirection.NONE,
                    Gtk.IconLookupFlags.NONE)
    except GLib.Error:
        pass
    return None


def product_logo(value, in_flatpak):
    """A hidden empty image does not reserve space or show a broken-image icon.

    `image.pixbuf` is the decoded GdkPixbuf (None for a themed icon or when
    there is no artwork): GTK4's Gtk.Image has no get_pixbuf().
    """
    image = Gtk.Image()
    image.set_halign(Gtk.Align.START)
    image.set_visible(False)
    image.pixbuf = None
    artwork = load_logo(value, in_flatpak)
    if artwork is not None:
        if isinstance(artwork, GdkPixbuf.Pixbuf):
            image.pixbuf = artwork
            artwork = Gdk.Texture.new_for_pixbuf(artwork)
        image.set_from_paintable(artwork)
        image.set_pixel_size(96)
        image.set_visible(True)
    return image
