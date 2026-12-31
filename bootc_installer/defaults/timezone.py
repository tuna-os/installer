# timezone.py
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

"""The time zone step. The selected zone goes into the recipe as
`timezone` (#292), an IANA name ("Europe/Berlin"); fisherman links
/etc/localtime to it in the installed system. A GeoIP guess, else this
system's zone, selects a row that the user sees before Next. With no row
selected the recipe has no `timezone`, and the image keeps its own."""

import json
import logging
import pathlib
import threading
import unicodedata
from gettext import gettext as _

from gi.repository import Adw, Gio, GLib, Gtk

from bootc_installer.core.timezones import (
    all_timezones,
    get_location,
    get_timezone_preview,
)
from bootc_installer.utils.field_check import ChoiceCheck, drop_focus_inside

logger = logging.getLogger("BootcInstaller::Timezone")


def _load_dinosaurs():
    try:
        data = Gio.resources_lookup_data(
            "/org/bootcinstaller/Installer/data/dinosaurs.json", 0
        )
        return json.loads(data.get_data().decode())
    except Exception:
        dev_path = pathlib.Path(__file__).resolve().parent.parent / "data" / "dinosaurs.json"
        try:
            return json.loads(dev_path.read_text())
        except Exception:
            return {}


_DINOSAURS = _load_dinosaurs()

# Names people search for that are not in the country's own name.
_COUNTRY_ALIASES = {"United States": ("USA",)}


def _country_regions(zones):
    """country -> its regions, sorted by country. A country can be in
    several: the United States is in America and in Pacific (#818)."""
    countries = {}
    for region, by_country in zones.items():
        for country in by_country:
            countries.setdefault(country, []).append(region)
    return dict(sorted(countries.items()))


def _fold(text):
    """Lower case without accents, for search."""
    return unicodedata.normalize("NFD", text).encode("ascii", "ignore").decode("utf-8").lower()


@Gtk.Template(resource_path="/org/bootcinstaller/Installer/gtk/widget-timezone.ui")
class TimezoneRow(Adw.ActionRow):
    __gtype_name__ = "TimezoneRow"

    select_button = Gtk.Template.Child()
    country_label = Gtk.Template.Child()

    def __init__(self, title, subtitle, tz_name, toggled_callback, parent_expander, **kwargs):
        super().__init__(**kwargs)
        self.title = title
        self.subtitle = subtitle
        self.tz_name = tz_name
        self.parent_expander = parent_expander

        self.set_use_markup(False)
        self.set_title(title)
        self.country_label.set_label(tz_name)

        self.select_button.connect("toggled", toggled_callback, self)
        self.parent_expander.connect("notify::expanded", self.update_time_preview)

    def update_time_preview(self, *args):
        tz_time, tz_date = get_timezone_preview(self.tz_name)
        self.set_subtitle(f"{tz_time} • {tz_date}")


@Gtk.Template(resource_path="/org/bootcinstaller/Installer/gtk/default-timezone.ui")
class BootcDefaultTimezone(Adw.Bin):
    __gtype_name__ = "BootcDefaultTimezone"

    page_header = Gtk.Template.Child()
    btn_next = Gtk.Template.Child()
    entry_search_timezone = Gtk.Template.Child()
    all_timezones_group = Gtk.Template.Child()
    current_tz_label = Gtk.Template.Child()
    current_location_label = Gtk.Template.Child()
    dinosaur_label = Gtk.Template.Child()
    problem_label = Gtk.Template.Child()

    # Countries filled in at each idle callback.
    POPULATE_BATCH = 40

    # The GeoIP answer and the rows arrive in either order (#712).
    __guess = None
    __guess_done = False
    __populating = False

    expanders_list = _country_regions(all_timezones)

    def __init__(self, window, distro_info, key, step, **kwargs):
        super().__init__(**kwargs)
        # Per page, made when the page is: not at import, before GTK is up.
        self.search_controller = Gtk.EventControllerKey.new()
        self.__window = window
        self.__distro_info = distro_info
        self.__key = key
        self.__step = step
        self.__step_num = step["num"]
        self.delta = True
        # The selected zone, an IANA name, or None.
        self.selected_timezone = None
        self.check = ChoiceCheck(window, "timezone", self.problem_label,
                                 on_change=self.__update_next)

        # signals
        self.btn_next.connect("clicked", self.__window.next)
        self.__window.carousel.connect("page-changed", self.timezone_verify)

        self.search_controller.connect("key-released", self.__on_search_key_pressed)
        self.entry_search_timezone.add_controller(self.search_controller)


    def gen_deltas(self):
        self.__expanders = []
        self.__tz_entries = []
        self.__generate_timezone_list_widgets()


    def del_deltas(self):
        drop_focus_inside(self)
        self.__tz_entries = []
        for i in self.__expanders:
            self.all_timezones_group.remove(i)
        self.__expanders = []


    def timezone_verify(self, carousel=None, idx=None):
        if idx is not None and idx != self.__step_num:
            return

        def timezone_verify_callback(result, *args):
            self.__guess = result
            self.__guess_done = True
            self.__preselect()

        # Daemon: a GeoIP request that hangs must not keep the process,
        # and with it the window, alive after Exit (#410).
        thread = threading.Thread(target=get_location, args=(timezone_verify_callback,),
                                  daemon=True)
        thread.start()

    def __preselect(self):
        """Select the row of the GeoIP guess, else of the local zone. Only
        while the user has picked none: a guess must not replace a pick on
        a second visit."""
        # Not before all rows are there, else another country's row of the
        # same zone can win: __populate_some calls again when they are.
        if self.selected_timezone is None and not self.__populating:
            match = self.__match_guess(self.__guess)
            if match is None:
                match = self.__match_zone(self.__local_zone())
            if match is not None:
                match.select_button.set_active(True)
                return
        self.__update_next()

    def __match_guess(self, guess):
        """The row of the city, else the first row of its zone. The row's
        own IANA name is what __on_row_toggle stores."""
        if not guess:
            return None
        city, country = guess.get_city_name(), guess.get_country_name()
        match = next((entry for entry in self.__tz_entries
                      if city == entry.title and country == entry.subtitle), None)
        if match is not None:
            return match
        get_zone = getattr(guess, "get_timezone_str", None)
        return self.__match_zone(get_zone() if callable(get_zone) else None)

    def __match_zone(self, zone):
        if not isinstance(zone, str) or not zone:
            return None
        return next((entry for entry in self.__tz_entries if entry.tz_name == zone), None)

    @staticmethod
    def __local_zone():
        try:
            return GLib.TimeZone.new_local().get_identifier()
        except Exception:
            logger.debug("Could not read the local time zone", exc_info=True)
            return None

    def test_auto_advance(self):
        """BOOTC_TEST and the demo tests: move on with what is selected
        now, which may be nothing (the image keeps its own value)."""
        self.__window.next()

    def retranslate(self):
        if getattr(self, "page_header", None) is not None:
            self.page_header.title = _("Date & Time")
            self.page_header.subtitle = _("Select your preferred timezone")
        if getattr(self, "entry_search_timezone", None) is not None:
            self.entry_search_timezone.set_placeholder_text(_("Search timezones"))
        if getattr(self, "btn_next", None) is not None:
            self.btn_next.set_tooltip_text(_("Next"))
        if getattr(self, "current_tz_label", None) is not None:
            prefix = self.current_tz_label.get_prev_sibling()
            if prefix is not None and hasattr(prefix, "set_label"):
                prefix.set_label(_("Current timezone: "))
        location = getattr(self, "_BootcDefaultTimezone__selected_location", None)
        if location is not None and getattr(self, "current_location_label", None) is not None:
            self.current_location_label.set_label(_("(at %s, %s)") % location)

    def get_finals(self):
        """`timezone` is the IANA name of the selected row. No key when no
        row is selected."""
        return {"timezone": self.selected_timezone} if self.selected_timezone else {}

    def __update_next(self, *args):
        check = getattr(self, "check", None)
        ok = check is None or check.ok
        # Next with no row: the image keeps its own zone.
        self.btn_next.set_sensitive(ok)

    def __on_search_key_pressed(self, *args):
        keywords = _fold(self.entry_search_timezone.get_text())

        if len(keywords) == 0:
            for entry in self.__tz_entries:
                entry.set_visible(True)
            for expander in self.__expanders:
                expander.set_visible(True)
                expander.set_expanded(False)
            return

        current_expander = 0
        current_country = self.__tz_entries[0].subtitle
        visible_entries = 0
        for entry in self.__tz_entries:
            names = (entry.get_title(), entry.subtitle, entry.tz_name,
                     *_COUNTRY_ALIASES.get(entry.subtitle, ()))
            match = any(keywords in _fold(name) for name in names)
            entry.set_visible(match)
            if entry.subtitle != current_country:
                self.__expanders[current_expander].set_expanded(True)
                self.__expanders[current_expander].set_visible(visible_entries != 0)
                visible_entries = 0
                current_country = entry.subtitle
                current_expander += 1
            visible_entries += match
        # The loop closes a country when the next one starts: close the last.
        self.__expanders[current_expander].set_expanded(True)
        self.__expanders[current_expander].set_visible(visible_entries != 0)

    def __on_row_toggle(self, check_button, widget):
        # A radio group: the row that is switched off emits too.
        if not check_button.get_active():
            return
        self.selected_timezone = widget.tz_name
        self.__selected_location = (widget.title, widget.subtitle)
        self.check.submit({"timezone": widget.tz_name})
        self.current_tz_label.set_label(widget.tz_name)
        self.current_location_label.set_label(_("(at %s, %s)") % (widget.title, widget.subtitle))

        country = widget.subtitle
        dino = _DINOSAURS.get(country)
        if dino:
            self.dinosaur_label.set_markup(
                f"🦴 <i>{dino['name']}</i> — discovered in {dino['location']}"
            )
            self.dinosaur_label.set_visible(True)
        else:
            self.dinosaur_label.set_label("")
            self.dinosaur_label.set_visible(False)

        self.__update_next()

    def __generate_timezone_list_widgets(self):
        def __populate_expander(expander, regions, country, *args):
            # Pairs, not a merged dict: two regions can share a city name.
            cities = [item for region in regions
                      for item in all_timezones[region][country].items()]
            for city, tzname in cities:
                timezone_row = TimezoneRow(city, country, tzname, self.__on_row_toggle, expander)
                self.__tz_entries.append(timezone_row)
                if len(self.__tz_entries) > 1:
                    timezone_row.select_button.set_group(self.__tz_entries[0].select_button)
                expander.add_row(timezone_row)
                # The rows are new on each visit: show the pick again.
                if tzname == self.selected_timezone:
                    timezone_row.select_button.set_active(True)

        expanders = self.__expanders
        pending = []
        for country, regions in self.expanders_list.items():
            if any(all_timezones[region][country] for region in regions):
                expander = Adw.ExpanderRow.new()
                # Plain text: "Turks & Caicos Is" is not markup.
                expander.set_use_markup(False)
                expander.set_title(country)
                expander.set_subtitle(", ".join(regions))
                self.all_timezones_group.add(expander)
                self.__expanders.append(expander)
                pending.append((expander, regions, country))

        def __populate_some(*args):
            # Some countries at each idle, in order: the page draws at once,
            # and two hundred countries are not two hundred callbacks.
            # The user left the page: these rows are no longer wanted.
            if expanders is not self.__expanders:
                return False
            for _batch in range(min(self.POPULATE_BATCH, len(pending))):
                __populate_expander(*pending.pop(0))
            if pending:
                GLib.idle_add(__populate_some)
                return False
            self.__populating = False
            if self.__guess_done:
                self.__preselect()
            return False

        if pending:
            self.__populating = True
            GLib.idle_add(__populate_some)
