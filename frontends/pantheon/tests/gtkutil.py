"""Small GTK4 helpers for the tests: the widget tree has no get_children()."""

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk  # noqa: E402


def children(widget):
    child = widget.get_first_child()
    while child is not None:
        yield child
        child = child.get_next_sibling()


def walk(widget):
    """widget and every descendant, depth first."""
    yield widget
    for child in children(widget):
        yield from walk(child)


def labels(widget):
    return [w for w in walk(widget) if isinstance(w, Gtk.Label)]


def texts(widget):
    return [w.get_text() for w in labels(widget)]


def buttons(widget):
    return [w for w in walk(widget) if isinstance(w, Gtk.Button)]


# GTK4 has no getter for the accessible label that update_property() sets
# (the AT-SPI typelib is not always there either). Record each label as it is
# set, on the Python wrapper of the widget, and read it back with
# accessible_name(). Importing this module installs the recorder; do it
# before the page is built.
_real_update_property = Gtk.Widget.update_property


def _recording_update_property(self, properties, values):
    for prop, value in zip(properties, values, strict=False):
        if prop == Gtk.AccessibleProperty.LABEL:
            self._recorded_accessible_name = value
    return _real_update_property(self, properties, values)


Gtk.Widget.update_property = _recording_update_property


def accessible_name(widget):
    """The label that a11y_name() / update_property(LABEL) gave `widget`,
    else the visible label of a button, else ''."""
    name = getattr(widget, "_recorded_accessible_name", None)
    if name is not None:
        return name
    if isinstance(widget, Gtk.Button):
        return widget.get_label() or ""
    return ""
