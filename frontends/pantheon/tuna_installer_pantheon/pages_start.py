"""The pages from the language to the disk: language, keyboard, time zone,
network, disclaimer, terms, Intel RST, welcome, source, destination, wipe.
GTK4 + Granite 7; the helpers are in pages_base."""

import threading

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk  # noqa: E402

from . import core, tour, ui  # noqa: E402
from . import locale as locale_checks  # noqa: E402
from .i18n import _  # noqa: E402
from .logo import product_logo  # noqa: E402
from .pages_base import (  # noqa: E402
    Page,
    SearchListPage,
    _warn_row,
    a11y_name,
)

__all__ = [
    "DestinationPage", "EulaPage", "KeyboardPage", "LanguagePage",
    "NetworkPage", "PrereleasePage", "RstPage", "SourcePage", "TimezonePage",
    "WelcomePage", "WipePage", "disk_label",
]


def _button_bar():
    """A row of buttons at the end, 6px apart (HIG creating-layouts)."""
    bar = ui.box(Gtk.Orientation.HORIZONTAL, ui.SPACING_ITEM)
    bar.set_halign(Gtk.Align.END)
    return bar


class LanguagePage(SearchListPage):
    title = _("Language")
    a11y_page_name = _("Language")
    a11y_search_name = _("Search languages")
    search_placeholder = _("Search languages")

    def values(self):
        # A session in the C locale has no language to preselect: the page
        # opens on "Keep the image's setting".
        return [name for name in locale_checks.available_languages()
                if locale_checks.is_language(name)]

    def current(self):
        return locale_checks.current_language()

    def label_for(self, value):
        return locale_checks.language_label(value)

    def keep(self):
        self.win.region.locale = ""
        self._note("")

    def pick(self, value):
        self.win.region.locale = value
        if not locale_checks.apply_language(value):
            self._note(_("The live session could not switch to {value}; "
                         "the installed system still uses it.").format(value=value))
        else:
            self._note("")

    def fragment(self):
        return {"locale": self.win.region.locale}


class KeyboardPage(SearchListPage):
    title = _("Keyboard layout")
    a11y_page_name = _("Keyboard layout")
    a11y_search_name = _("Search keyboards")
    search_placeholder = _("Search keyboards")

    def __init__(self, win):
        super().__init__(win)
        self.test_entry = Gtk.Entry()
        self.test_entry.set_placeholder_text(_("Type here to test the layout"))
        self.append(self.test_entry)

    def values(self):
        return locale_checks.available_keyboard_layouts()

    def current(self):
        return locale_checks.current_keyboard_layout()

    def label_for(self, value):
        return locale_checks.keyboard_label(value)

    def keep(self):
        self.win.region.keyboard_layout = ""

    def pick(self, value):
        self.win.region.keyboard_layout = value
        locale_checks.apply_keyboard_layout(value)

    def fragment(self):
        layout = self.win.region.keyboard_layout
        return {"keyboard": {"layout": layout}} if layout else {}


class TimezonePage(SearchListPage):
    title = _("Time zone")
    a11y_page_name = _("Time zone")
    a11y_search_name = _("Search time zones")
    search_placeholder = _("Search time zones")

    def __init__(self, win):
        super().__init__(win)
        hint = ui.dim_label(_("Pick the closest city. The installer never detects "
                              "the location; the choice stays on this computer."))
        self.append(hint)
        # Location services for the installed system (ConfigureTarget
        # privacy.locationServices, default false). Off until the person
        # touches it: the daemon only hears about a changed choice.
        self.location_check = Gtk.CheckButton(
            label=_("Allow apps to determine the location"))
        self.location_check.connect("toggled", self._on_location_toggled)
        self.append(self.location_check)

    def values(self):
        return sorted(locale_checks.available_timezones(),
                      key=lambda zone: locale_checks.timezone_label(zone).casefold())

    def label_for(self, value):
        return locale_checks.timezone_label(value)

    def keep(self):
        self.win.region.timezone = ""
        self._note("")

    def current(self):
        return locale_checks.current_timezone()

    def pick(self, value):
        self.win.region.timezone = value
        if not locale_checks.apply_timezone(value):
            self._note(_("The live session clock could not change; "
                         "the installed system still uses {value}.").format(value=value))
        else:
            self._note("")

    def _on_location_toggled(self, _button):
        self.win.region.location_services = self.location_check.get_active()
        self.check.submit(self.fragment())

    def fragment(self):
        picked = {"timezone": self.win.region.timezone}
        changed = self.win.region.location_services
        if changed is not None:
            picked["privacy"] = {"locationServices": bool(changed)}
        return picked


class NetworkPage(Page):
    title = _("Network")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Network"))
        self.status = _warn_row("")
        self.append(self.status)
        bar = _button_bar()
        self.settings_btn = a11y_name(
            Gtk.Button(label=_("Network settings")), _("Network settings"))
        self.settings_btn.connect("clicked", self._on_settings)
        bar.append(self.settings_btn)
        self.recheck_btn = a11y_name(
            Gtk.Button(label=_("Recheck")), _("Recheck"))
        self.recheck_btn.connect("clicked", lambda *_a: self.on_enter())
        bar.append(self.recheck_btn)
        self.append(bar)
        self.online = True

    def should_show(self):
        describe = getattr(self.win, "describe_connectivity", None)
        if describe is None:
            return True
        try:
            needs, _offline = describe()
        except Exception:  # noqa: BLE001 - never trap the wizard on a check
            return True
        return bool(needs)

    def on_enter(self):
        self._set(True, _("Checking network connection…"))
        image = ""
        source = getattr(self.win, "source_and_target", None)
        if callable(source):
            try:
                image = (source()[0] or "")
            except Exception:  # noqa: BLE001 - the check answers, not raises
                image = ""
        if core.dry_run():
            self._set(True, "")
            return

        def probe():
            ok = locale_checks.has_connectivity(imgref=image)
            GLib.idle_add(self._done, ok)

        threading.Thread(target=probe, daemon=True).start()

    def _done(self, ok):
        self._set(ok, "" if ok else _(
            "No network connection. Connect, then press Recheck."))
        refresh = getattr(self.win, "refresh_nav", None)
        if refresh is not None:
            refresh()
        return False

    def _on_settings(self, *_args):
        if not core.open_network_settings():
            self._set(False, _(
                "No network settings tool was found. Connect with the "
                "panel's network icon, then press Recheck."))

    def _set(self, ok, message):
        self.online = ok
        if message:
            self.status.label.set_text(message)
        self.status.set_visible(bool(message))

    def can_continue(self):
        return self.online


class PrereleasePage(Page):
    title = _("Disclaimer")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Disclaimer"))
        _release, experiment = core.release_info()
        body = Gtk.Label(xalign=0, wrap=True)
        if experiment:
            body.set_text(experiment)
        else:
            body.set_text(_(
                "This is pre-release software. It may break, and it may "
                "lose data. Do not install it on a computer that matters."))
        self.append(body)

    def should_show(self):
        return core.show_prerelease()


class EulaPage(Page):
    title = _("Terms of use")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Terms of use"))
        scroll = Gtk.ScrolledWindow(hexpand=True, vexpand=True)
        self.text = Gtk.TextView(editable=False, wrap_mode=Gtk.WrapMode.WORD)
        self.loaded, text = self._load()
        self.text.get_buffer().set_text(text, -1)
        scroll.set_child(self.text)
        self.append(scroll)
        self.accept = Gtk.CheckButton(
            label=_("I have read and accept the Terms of Use"))
        self.accept.connect("toggled", lambda *_a: self.win.refresh_nav())
        # eula-unreadable (spec): nothing to accept, so the only way out
        # is Power off.
        self.accept.set_visible(self.loaded)
        self.append(self.accept)
        self.off_btn = Gtk.Button(label=_("Power off"))
        self.off_btn.set_halign(Gtk.Align.START)
        self.off_btn.connect(
            "clicked", lambda *_a: core.host_run(["systemctl", "poweroff"]))
        self.off_btn.set_visible(not self.loaded)
        self.append(self.off_btn)

    def should_show(self):
        return bool(core.find_eula())

    def _load(self):
        path = core.find_eula()
        try:
            with open(path, encoding="utf-8") as handle:
                return True, handle.read()
        except OSError:
            return False, _("The terms could not be loaded.")

    def can_continue(self):
        return self.accept.get_active()


class RstPage(Page):
    title = _("Intel RST")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Intel RST"))
        alert = _warn_row(_(
            "This computer uses Intel RST (RAID mode), which can hide disks. "
            "If the disk that you want is not in the list of the next step, "
            "switch the storage to AHCI in the firmware settings."), alert=True)
        self.append(alert)
        bar = _button_bar()
        self.off_btn = Gtk.Button(label=_("Power off"))
        self.off_btn.connect(
            "clicked", lambda *_a: core.host_run(["systemctl", "poweroff"]))
        bar.append(self.off_btn)
        self.append(bar)

    def should_show(self):
        try:
            return bool(core.rst_detected())
        except Exception:  # noqa: BLE001 - a gate must never trap the wizard
            return False


class WelcomePage(Page):
    # Flavour text is branding copy (shared/branding): the product's own
    # welcome line first, then what this assistant does. The heading is a
    # Granite.Placeholder (HIG welcome-screen), not a page title.
    title = core.BRANDING.text("welcome_title")
    show_title = False

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Welcome"))
        self.logo = product_logo(core.BRANDING.logo, core.IN_FLATPAK)
        self.prepend(self.logo)
        subtitle = core.BRANDING.text("welcome_subtitle")
        body = _(
            "This assistant installs {product} on this computer.\n\n"
            "You'll choose what to install and where; nothing is written to "
            "any disk until you confirm on the final step.").format(
                product=core.PRODUCT_NAME)
        text = (subtitle + "\n\n" + body) if subtitle else body
        self.placeholder = ui.placeholder(
            self.title, GLib.markup_escape_text(text))
        self.append(self.placeholder)
        # Try or install (spec `try-or-install`): trying quits the wizard
        # and leaves the live session running; installing walks on.
        self.try_btn = a11y_name(Gtk.Button(
            label=_("Try {product}").format(product=core.PRODUCT_NAME)),
            _("Try {product}").format(product=core.PRODUCT_NAME))
        self.try_btn.set_halign(Gtk.Align.CENTER)
        self.try_btn.connect("clicked", self._on_try)
        self.append(self.try_btn)
        # A first-run tour of the catalog's image families (tour.py), shown
        # where a newcomer actually waits. Below-minimum machines never
        # reach this page: the app shows a blocking RAM/CPU/UEFI gate
        # instead (gates.py), so there is no warn-inline here anymore.
        # GNOME blocks the same way; warn-and-continue was this
        # frontend's alone.
        self.tour = tour.TourCarousel()
        self.append(self.tour)
        self.tour.set_slides(tour.slides_from_catalog(core.load_catalog().roots))

    def _on_try(self, *_args):
        """End the wizard; the live session keeps running."""
        root = self.get_root()
        application = root.get_application() if root is not None else None
        if application is not None:
            application.quit()


class SourcePage(Page):
    title = _("What do you want to install?")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Image"))
        # Live media and the offline images are fisherman's facts (probe's
        # `live` and `offline`), read on the host.
        self.live = core.is_live()
        self.live_image = core.live_image()
        self.offline_refs = core.offline_images()
        self.catalog = core.load_catalog()
        self.leaves = list(self.catalog.leaves)

        self.radios = []
        # The group's unseen member: active when no row is. A check group
        # needs a head, and the contract is that nothing is selected until
        # the branding or the catalog names a default (#289).
        self._none = Gtk.CheckButton()
        self._rows = []

        def add_radio(label_text, sub, payload, offline):
            radio = Gtk.CheckButton(label=label_text)
            radio.set_group(self._none)
            radio.payload = payload
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
            box.set_margin_top(4)
            box.set_margin_bottom(4)
            box.append(radio)
            subline = Gtk.Label(xalign=0)
            tagged = (sub + "   " + _("[available offline]")).strip() if offline else sub
            subline.set_markup(
                f"<small><tt>{GLib.markup_escape_text(tagged)}</tt></small>")
            subline.add_css_class(ui.DIM)
            subline.set_margin_start(28)
            box.append(subline)
            self.listbox.append(box)
            self.radios.append(radio)
            self._rows.append((box, f"{label_text} {sub}".casefold()))
            return radio

        # The list is flat and the bundled catalog has 177 leaves: a filter
        # on the row label and the image reference.
        self.search = Gtk.SearchEntry()
        self.search.set_placeholder_text(_("Search images"))
        self.search.connect("search-changed", self._on_search)
        self.append(self.search)

        self.listbox = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        scroll = Gtk.ScrolledWindow(hexpand=True, vexpand=True)
        scroll.set_child(self.listbox)
        self.append(scroll)

        selected = None
        if self.live:
            # The same row GNOME shows: welcome_install and its subtitle. The
            # "[available offline]" tag already says no download is needed.
            # On live media this row is the selection at the start.
            selected = add_radio(
                core.BRANDING.text("welcome_install") + " " + _("(this system)"),
                core.BRANDING.text("welcome_install_subtitle"), {"live": True}, True)

        def sort_key(leaf):
            return (leaf.imgref not in self.offline_refs, leaf.breadcrumb.casefold())

        # Off live media: the branding's default_image, then the catalog's,
        # else nothing. Never the first row.
        default = None if self.live else self.catalog.default_leaf(
            core.BRANDING.default_image)
        for leaf in sorted(self.leaves, key=sort_key):
            # The breadcrumb, not the leaf's name: fifteen leaves of the
            # bundled catalog are called "Stable".
            radio = add_radio(leaf.breadcrumb, leaf.imgref, {"leaf": leaf},
                              leaf.imgref in self.offline_refs)
            if leaf is default:
                selected = radio
        (selected or self._none).set_active(True)
        for radio in self.radios:
            radio.connect("toggled", self._on_toggled)

        self.choose = Gtk.Label(label=_("Choose an image to continue."), xalign=0)
        self.choose.add_css_class(ui.DIM)
        self.append(self.choose)
        if not self.radios:
            self.search.set_visible(False)
            self.append(_warn_row(_(
                "No image catalog found and this is not a live system. "
                "Check that images.json is installed.")))
        self._sync_hint()

    def should_show(self):
        # The daemon installs the medium's own image and takes no other, so
        # there is nothing to choose (as in KDE and COSMIC).
        return not (core.backend() == "daemon" and self.live)

    def _on_search(self, entry):
        needle = entry.get_text().strip().casefold()
        for box, haystack in self._rows:
            box.set_visible(needle in haystack)

    def _on_toggled(self, *_args):
        self._sync_hint()
        refresh = getattr(self.win, "refresh_nav", None)
        if refresh is not None:
            refresh()

    def _sync_hint(self):
        self.choose.set_visible(bool(self.radios) and self.selection() is None)

    def can_continue(self):
        # Held until a row is selected: there is no silent first choice.
        return self.selection() is not None

    def selection(self):
        for r in self.radios:
            if r.get_active():
                return r.payload
        return None


def disk_label(disk):
    """One destination row: the title (model, else path), then the path,
    fisherman's size label and the bus, in the order every frontend uses."""
    bits = [disk["title"], disk["path"], disk["size_label"], disk["transport_label"]]
    return "    ".join(b for b in bits if b)


def unusable_disk_label(disk):
    """One row for a listed disk that is too small to pick."""
    from bootc_shared import probe as fisherman_probe

    return _("{title} ({path}) — needs at least {minimum}").format(
        title=disk["title"], path=disk["path"],
        minimum=fisherman_probe.format_size(disk["minimal_size_bytes"] or 0))


def forced_erase_text(disk):
    """The disk page's warning for a disk with a forced fit: why the install
    cannot keep the data on this core.daemon_disk_view() row."""
    from bootc_shared import probe as fisherman_probe

    names = {"title": disk["title"], "path": disk["path"]}
    if disk["fit"] == "conflicting_disk_label_present":
        return _("The partition table of {title} ({path}) does not allow "
                 "another system. Everything on the disk will be erased."
                 ).format(**names)
    return _("{title} ({path}) has {free} free, and the installation needs "
             "{minimum}. Everything on the disk will be erased.").format(
        free=fisherman_probe.format_size(disk["free_bytes"] or 0),
        minimum=fisherman_probe.format_size(disk["minimal_size_bytes"] or 0),
        **names)


class DestinationPage(Page):
    title = _("Where should {product} be installed?").format(product=core.PRODUCT_NAME)

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Disk selection"))
        self.radios = []
        self.listbox = Gtk.Box(orientation=Gtk.Orientation.VERTICAL,
                               spacing=ui.SPACING_ITEM, vexpand=True)
        self.append(self.listbox)
        self.warn = _warn_row("")
        self.warn_label = self.warn.label
        # The warning sits at the bottom of the page.
        self.append(self.warn)

    def _clear(self):
        child = self.listbox.get_first_child()
        while child is not None:
            self.listbox.remove(child)
            child = self.listbox.get_first_child()

    def _add_disk_radio(self, group, disk):
        radio = Gtk.CheckButton(label=disk_label(disk))
        if group is not None:
            radio.set_group(group)
        else:
            # Alone in its group the first disk is the pick, as a radio
            # button would be.
            radio.set_active(True)
        radio.disk = disk
        radio.connect("toggled", self._update_warning)
        self.listbox.append(radio)
        self.radios.append(radio)
        return radio

    def on_enter(self):
        self._clear()
        self.radios = []
        if core.backend() == "daemon":
            self._enter_daemon()
        else:
            self._enter_recipe()
        self._update_warning()

    def _enter_recipe(self):
        group = None
        disks, error = core.candidate_disks()
        for disk in disks:
            radio = self._add_disk_radio(group, disk)
            group = group or radio
        if not disks:
            self._empty_state(error)

    def _enter_daemon(self):
        group = None
        rows, error = core.daemon_disk_view()
        if sum(1 for row in rows if row["eligible"]) > 1:
            # Two disks or more: the person names the one to erase. A check
            # group can start with none active through an unseen head.
            group = self._none = Gtk.CheckButton()
        for row in rows:
            if row["eligible"]:
                radio = self._add_disk_radio(group, row)
                group = group or radio
            else:
                # A too-small disk sits in the list with the minimum size
                # (spec disk rows): visible, never selectable.
                if row["excluded_reason"] not in ("", "too_small"):
                    # The medium itself, a loop device, a DVD drive: not a
                    # disk that a person could make fit.
                    continue
                dim = Gtk.Label(xalign=0, label=unusable_disk_label(row))
                dim.set_sensitive(False)
                self.listbox.append(dim)
        if not self.radios:
            self._empty_state(error)

    def _empty_state(self, error):
        if error:
            self.listbox.append(_warn_row(
                _("Could not detect disks: {error}").format(error=error)))
        else:
            self.listbox.append(_warn_row(
                _("No disk of at least 50 GiB was found. Connect one to install to.")))
        bar = _button_bar()
        rescan = Gtk.Button(label=_("Rescan"))
        rescan.connect("clicked", lambda *_a: self.on_enter())
        bar.append(rescan)
        power = Gtk.Button(label=_("Power off"))
        power.connect("clicked", self._on_power_off)
        bar.append(power)
        self.listbox.append(bar)

    def _on_power_off(self, *_args):
        if core.backend() == "daemon":
            try:
                core.get_daemon().shutdown("poweroff")
                return
            except Exception:  # noqa: BLE001 - fall back to the host command
                pass
        core.host_run(["systemctl", "poweroff"])

    def _update_warning(self, *_args):
        d = self.selected_disk()
        if d and core.disk_can_share(d):
            # The wipe-or-free page comes next and starts on free space.
            self.warn_label.set_text(
                _("{title} ({path}) has data. The next step asks whether to "
                  "keep it.").format(title=d["title"], path=d["path"]))
        elif d and d.get("fit") in core.FORCED_FITS:
            self.warn_label.set_text(forced_erase_text(d))
        elif d:
            self.warn_label.set_text(
                _("Everything on {title} ({path}) will be erased.").format(
                    title=d["title"], path=d["path"]))
        self.warn.set_visible(d is not None)
        # With no disk picked at the start, the pick is what allows Next.
        refresh = getattr(self.win, "refresh_nav", None)
        if refresh is not None:
            refresh()

    def can_continue(self):
        return self.selected_disk() is not None

    def selected_disk(self):
        for r in self.radios:
            if r.get_active():
                return r.disk
        return None


class WipePage(Page):
    title = _("Existing data found")

    def __init__(self, win):
        super().__init__(win)
        # The disk the current choice is about; None before the first visit.
        self._choice_disk = None
        a11y_name(self, _("Existing data found"))
        self.detail = Gtk.Label(xalign=0, wrap=True)
        self.append(self.detail)
        self.free_radio = Gtk.CheckButton(label=_("Install to Free Space"))
        self.append(self.free_radio)
        self.wipe_radio = Gtk.CheckButton(label=_("Use Entire Disk"))
        self.wipe_radio.set_group(self.free_radio)
        self.append(self.wipe_radio)
        # Before the signals: building the page is not a choice.
        self.free_radio.set_active(True)
        self.free_radio.connect("toggled", self._on_choice)
        self.wipe_radio.connect("toggled", self._on_choice)

    def disk(self):
        select = getattr(self.win.pages.get("destination"), "selected_disk",
                         None)
        return select() if callable(select) else None

    def should_show(self):
        # Daemon-only: the recipe probe has no existing-data facts, so the
        # legacy path keeps its erase warning on the disk page instead.
        if core.backend() != "daemon":
            return False
        return core.disk_can_share(self.disk())

    def install_mode(self):
        """The mode the install sends: the choice while this page applies to
        the selected disk, else erase. A skipped page never decides, not
        even with a choice made earlier for another disk."""
        if not self.should_show():
            return "erase"
        return self.win.install_mode

    def on_enter(self):
        disk = self.disk() or {}
        systems = ", ".join(
            (disk.get("existing_data") or {}).get("operatingSystems") or [])
        found = systems or _("a partitioned disk")
        self.detail.set_text(
            _("{title} holds {found}. Keep it and install into the free "
              "space, or erase the whole disk.").format(
                title=disk.get("title", ""), found=found))
        # Each disk starts on the choice that keeps its data; coming back to
        # the same disk keeps what the person picked.
        if disk != self._choice_disk:
            self._choice_disk = disk
            self.free_radio.set_active(True)
        self._on_choice()

    def _on_choice(self, *_args):
        mode = "erase" if self.wipe_radio.get_active() else "free_space"
        self.win.install_mode = mode
