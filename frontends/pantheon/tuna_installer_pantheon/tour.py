"""A first-run tour carousel, mirroring GNOME's views/tour.py.

GNOME renders its tour slides as full wizard steps from recipe.json's tour
pages (title, description, resource or image). This frontend keeps its
wizard pages (DESIGN.md, PAGE_ORDER) and shows the tour where a newcomer
actually waits: on the welcome page, as a small carousel of the catalog's
own entries -- each image family in its own words, so the slide text can
never drift from what the source page offers.

Slides come from the catalog roots (a root's name and desc/subtitle), which
is the content this frontend already loads for the source page. No slides
(no catalog, or roots without text) means no carousel: the welcome page is
unchanged.
"""

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk  # noqa: E402

from . import ui  # noqa: E402
from .i18n import _  # noqa: E402


def slides_from_catalog(catalog):
    """One {title, description} slide per catalog root that has both.

    `catalog` is core.load_catalog().roots. Roots
    carry the family name and desc; leaves carry imgrefs, which are not tour
    material. Order is the catalog's own.
    """
    slides = []
    for root in catalog or []:
        title = (root.name or "").strip()
        description = (root.desc or root.subtitle or "").strip()
        if title and description:
            slides.append({"title": title, "description": description})
    return slides


class TourCarousel(Gtk.Box):
    """A small slide carousel: title, description, and a linked pager.

    Always advancable: a tour never gates the install, which is also why
    the wizard's Next stays independent of it. The pager buttons are flat
    and icon-only, with tooltips.
    """

    def __init__(self):
        super().__init__(orientation=Gtk.Orientation.VERTICAL,
                         spacing=ui.SPACING_ITEM, margin_top=ui.MARGIN)
        self._slides = []
        self._index = 0

        self.stack = Gtk.Stack()
        self.append(self.stack)

        pager = Gtk.Box(spacing=ui.SPACING_ITEM)
        pager.set_halign(Gtk.Align.CENTER)
        self.prev_btn = ui.icon_button("go-previous-symbolic", _("Previous"))
        self.next_btn = ui.icon_button("go-next-symbolic", _("Next"))
        self.prev_btn.connect("clicked", lambda *_args: self.show(self._index - 1))
        self.next_btn.connect("clicked", lambda *_args: self.show(self._index + 1))
        self.position = Gtk.Label()
        pager.append(self.prev_btn)
        pager.append(self.position)
        pager.append(self.next_btn)
        self.pager = pager
        self.append(pager)

    def set_slides(self, slides):
        """Replace the slides; an empty list hides the whole carousel."""
        child = self.stack.get_first_child()
        while child is not None:
            following = child.get_next_sibling()
            self.stack.remove(child)
            child = following
        self._slides = list(slides or [])
        self._index = 0
        for number, slide in enumerate(self._slides):
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
            title = ui.header_label(slide["title"])
            body = Gtk.Label(xalign=0, wrap=True, label=slide["description"])
            box.append(title)
            box.append(body)
            self.stack.add_named(box, str(number))
        self.set_visible(bool(self._slides))
        self.show(0)

    def show(self, index):
        """Show slide `index`, clamped. Out-of-range is a no-op past the
        clamp, so holding > parks on the last slide instead of wrapping."""
        if not self._slides:
            return
        self._index = max(0, min(len(self._slides) - 1, index))
        self.stack.set_visible_child_name(str(self._index))
        self.position.set_text(_("{current} of {total}").format(
            current=self._index + 1, total=len(self._slides)))
        self.prev_btn.set_sensitive(self._index > 0)
        self.next_btn.set_sensitive(self._index < len(self._slides) - 1)

    def __len__(self):
        return len(self._slides)
