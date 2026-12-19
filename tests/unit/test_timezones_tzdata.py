"""The time zone step's own data paths: the GWeather tree walk, the tzdata
fallback when its files are absent or damaged, and the clock preview.

Before these the unit and UI suites together left the error paths of
tzdata_zones(), the whole _gweather_regions() walk and
get_timezone_preview() unrun (coverage run 45665116680)."""

import datetime
import importlib
import os
import sys
import tempfile
import types
import unittest
from unittest.mock import MagicMock, patch

REGION, COUNTRY, CITY = 1, 2, 3


class _Node:
    """One GWeather.Location: the methods the tree walk calls."""

    def __init__(self, level, name, zone=None, children=()):
        self._level, self._name, self._zone = level, name, zone
        self._children = list(children)
        self._parent = None
        for child in self._children:
            child._parent = self

    def next_child(self, previous):
        if previous is None:
            return self._children[0] if self._children else None
        for index, child in enumerate(self._children):
            if child is previous:
                following = index + 1
                return self._children[following] if following < len(self._children) else None
        return None

    def get_parent(self):
        return self._parent

    def get_level(self):
        return self._level

    def get_name(self):
        return self._name

    def get_city_name(self):
        return self._name

    def get_timezone_str(self):
        return self._zone


def _import_timezones(world=None):
    """bootc_installer.core.timezones with GWeather and GLib stubbed.

    With no world the module has no GWeather and builds its zones from
    tzdata."""
    gweather = None
    if world is not None:
        gweather = types.SimpleNamespace(
            Location=types.SimpleNamespace(get_world=lambda: world),
            LocationLevel=types.SimpleNamespace(REGION=REGION, COUNTRY=COUNTRY, CITY=CITY),
        )
    glib = types.SimpleNamespace(idle_add=lambda fn, *a: fn(*a))
    repo = types.SimpleNamespace(GLib=glib)
    if gweather is not None:
        repo.GWeather = gweather
    gi = types.SimpleNamespace(repository=repo, require_version=lambda *a, **k: None)
    mods = {"gi": gi, "gi.repository": repo, "requests": MagicMock()}
    with patch.dict(sys.modules, mods):
        sys.modules.pop("bootc_installer.core.timezones", None)
        mod = importlib.import_module("bootc_installer.core.timezones")
    return mod


class TestGweatherRegions(unittest.TestCase):
    def test_tree_walk_builds_region_country_city_zone(self):
        paris = _Node(CITY, "Paris", "Europe/Paris")
        lyon = _Node(CITY, "Lyon", "Europe/Paris")
        berlin = _Node(CITY, "Berlin", "Europe/Berlin")
        tokyo = _Node(CITY, "Tokyo", "Asia/Tokyo")
        world = _Node(None, "World", children=[
            _Node(REGION, "Europe", children=[
                _Node(COUNTRY, "France", children=[paris, lyon]),
                _Node(COUNTRY, "Germany", children=[berlin]),
            ]),
            _Node(REGION, "Asia", children=[
                _Node(COUNTRY, "Japan", children=[tokyo]),
            ]),
        ])
        mod = _import_timezones(world)
        self.assertEqual(mod.regions, {
            "Europe": {
                "France": {"Paris": "Europe/Paris", "Lyon": "Europe/Paris"},
                "Germany": {"Berlin": "Europe/Berlin"},
            },
            "Asia": {"Japan": {"Tokyo": "Asia/Tokyo"}},
        })
        self.assertEqual(list(mod.all_timezones), ["Asia", "Europe"])

    def test_empty_world_falls_back_to_tzdata(self):
        mod = _import_timezones(_Node(None, "World"))
        self.assertEqual(mod.regions, mod.tzdata_regions(mod.TZDATA_ZONES))


def _zoneinfo_dir(iso3166, zone1970):
    directory = tempfile.TemporaryDirectory()
    for name, text in (("iso3166.tab", iso3166), ("zone1970.tab", zone1970)):
        if text is not None:
            with open(os.path.join(directory.name, name), "w", encoding="utf-8") as stream:
                stream.write(text)
    return directory


class TestTzdataZones(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.mod = _import_timezones()

    def test_absent_files_give_no_zones(self):
        with tempfile.TemporaryDirectory() as empty:
            self.assertEqual(self.mod.tzdata_zones(empty), [])

    def test_one_file_missing_gives_no_zones(self):
        with _zoneinfo_dir("FR\tFrance\n", None) as directory:
            self.assertEqual(self.mod.tzdata_zones(directory), [])

    def test_unreadable_country_line_gives_no_zones(self):
        # A line without a tab cannot be split into code and name.
        with _zoneinfo_dir("FR France\n", "FR\t+4852+00220\tEurope/Paris\n") as directory:
            self.assertEqual(self.mod.tzdata_zones(directory), [])

    def test_short_and_bad_rows_are_skipped(self):
        zone1970 = (
            "# comment\n"
            "\n"
            "FR\t+4852+00220\n"                     # no zone name
            "DE\tnot-a-coordinate\tEurope/Berlin\n"  # a coordinate that does not parse
            "ES\t+4024-00341\tEurope/Madrid\n"
        )
        with _zoneinfo_dir("# header\nES\tSpain\nFR\tFrance\n", zone1970) as directory:
            zones = self.mod.tzdata_zones(directory)
        self.assertEqual([row[0] for row in zones], ["Europe/Madrid"])
        zone, country, lat, lon = zones[0]
        self.assertEqual(country, "Spain")
        self.assertAlmostEqual(lat, 40 + 24 / 60)
        self.assertAlmostEqual(lon, -(3 + 41 / 60))

    def test_unknown_country_code_is_kept_as_the_name(self):
        with _zoneinfo_dir("FR\tFrance\n", "ZZ,FR\t+4852+00220\tEurope/Paris\n") as directory:
            zones = self.mod.tzdata_zones(directory)
        self.assertEqual([row[:2] for row in zones], [("Europe/Paris", "ZZ")])


class TestTimezonePreview(unittest.TestCase):
    def test_preview_is_computed_once_per_zone(self):
        mod = _import_timezones()
        mod.tz_preview_cache.clear()
        calls = []

        def zone(name):
            calls.append(name)
            return datetime.timezone.utc

        with patch.object(mod, "ZoneInfo", zone):
            first = mod.get_timezone_preview("Etc/UTC")
            second = mod.get_timezone_preview("Etc/UTC")
        self.assertEqual(calls, ["Etc/UTC"])
        self.assertIs(first, second)
        clock, date = first
        self.assertRegex(clock, r"^\d\d:\d\d$")
        self.assertRegex(date, r"^\w+, \d\d \w+ \d{4}$")


if __name__ == "__main__":
    unittest.main()
