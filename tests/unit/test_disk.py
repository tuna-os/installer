"""Unit tests for defaults/disk.py pure logic.

GTK widgets are stubbed at import time, and widget subclasses are instantiated
with __new__ plus manual attribute injection so no display is required.
"""

import importlib
import sys
import types
import unittest
from unittest.mock import MagicMock


class _StubWidget:
    def __init__(self, *args, **kwargs):
        self._title = ""
        self._subtitle = ""
        self._sensitive = True
        self._activatable = True
        self._prefixes = []
        self._children = []

    def get_text(self):
        return ""

    def set_text(self, value):
        pass

    def get_active(self):
        return False

    def set_visible(self, value):
        pass

    def get_visible(self):
        return False

    def set_title(self, value):
        self._title = value

    def get_title(self):
        return self._title

    def set_subtitle(self, value):
        self._subtitle = value

    def get_subtitle(self):
        return self._subtitle

    def set_sensitive(self, value):
        self._sensitive = value

    def get_sensitive(self):
        return self._sensitive

    def set_activatable(self, value):
        self._activatable = value

    def get_activatable(self):
        return self._activatable

    def add_prefix(self, widget):
        self._prefixes.append(widget)

    def add(self, widget):
        self._children.append(widget)


class _Template:
    def __call__(self, *args, **kwargs):
        return lambda cls: cls

    def Child(self, *args, **kwargs):
        return None


def _build_gi_stubs():
    gi_mod = types.ModuleType("gi")
    repo_mod = types.ModuleType("gi.repository")

    gtk_mod = types.ModuleType("gi.repository.Gtk")
    gtk_mod.Template = _Template()
    gtk_mod.Box = _StubWidget
    gtk_mod.CheckButton = _StubWidget
    gtk_mod.Image = types.SimpleNamespace(new_from_icon_name=lambda *a, **kw: _StubWidget())
    gtk_mod.DropDown = types.SimpleNamespace(new_from_strings=lambda *a, **kw: _StubWidget())
    gtk_mod.StringList = types.SimpleNamespace(new=lambda *a, **kw: [])
    gtk_mod.Align = types.SimpleNamespace(CENTER=0)

    adw_mod = types.ModuleType("gi.repository.Adw")
    adw_mod.Bin = _StubWidget
    adw_mod.ActionRow = _StubWidget
    adw_mod.Window = _StubWidget
    adw_mod.Dialog = _StubWidget
    adw_mod.EntryRow = _StubWidget
    adw_mod.ComboRow = _StubWidget
    adw_mod.SwitchRow = _StubWidget
    adw_mod.PreferencesGroup = _StubWidget
    adw_mod.PreferencesPage = _StubWidget
    adw_mod.ExpanderRow = _StubWidget
    adw_mod.Toast = types.SimpleNamespace(new=lambda *a, **kw: MagicMock())

    gobject_mod = types.ModuleType("gi.repository.GObject")
    gobject_mod.Property = lambda *a, **kw: (lambda f: property(f))
    gobject_mod.SignalFlags = types.SimpleNamespace(RUN_FIRST=0)

    gio_mod = types.ModuleType("gi.repository.Gio")
    glib_mod = MagicMock()
    gdk_mod = MagicMock()

    for name, mod in [
        ("Gtk", gtk_mod),
        ("Adw", adw_mod),
        ("GObject", gobject_mod),
        ("Gio", gio_mod),
        ("GLib", glib_mod),
        ("Gdk", gdk_mod),
    ]:
        setattr(repo_mod, name, mod)
        sys.modules[f"gi.repository.{name}"] = mod

    gi_mod.repository = repo_mod
    gi_mod.require_version = lambda *a, **kw: None
    sys.modules["gi"] = gi_mod
    sys.modules["gi.repository"] = repo_mod


def _build_core_stubs():
    disks_mod = types.ModuleType("bootc_installer.core.disks")

    class _DisksManager:
        error = None

        def all_disks(self):
            return []

        def too_small_disks(self):
            return []

    class _Diskutils:
        @staticmethod
        def pretty_size(size):
            return f"{size} B"

    class _Partition:
        def __init__(self, size=0, partition="/dev/fake1", fs_type="", pretty_size=""):
            self.size = size
            self.partition = partition
            self.fs_type = fs_type
            self.pretty_size = pretty_size or str(size)

        def __lt__(self, other):
            return self.partition < other.partition

    disks_mod.DisksManager = _DisksManager
    disks_mod.Diskutils = _Diskutils
    disks_mod.Partition = _Partition
    sys.modules["bootc_installer.core.disks"] = disks_mod

    system_mod = types.ModuleType("bootc_installer.core.system")

    class _Systeminfo:
        @staticmethod
        def is_uefi():
            return True

        @staticmethod
        def generate_hostname():
            return "generated-host"

    system_mod.Systeminfo = _Systeminfo
    sys.modules["bootc_installer.core.system"] = system_mod


def _import_disk_fresh():
    managed_modules = [
        "gi",
        "gi.repository",
        "gi.repository.Gtk",
        "gi.repository.Adw",
        "gi.repository.GObject",
        "gi.repository.Gio",
        "gi.repository.GLib",
        "gi.repository.Gdk",
        "bootc_installer.core.disks",
        "bootc_installer.core.system",
    ]
    originals = {name: sys.modules.get(name) for name in managed_modules}

    _build_gi_stubs()
    _build_core_stubs()
    sys.modules.pop("bootc_installer.defaults.disk", None)
    import bootc_installer.defaults as defaults_pkg
    defaults_pkg.__dict__.pop("disk", None)

    try:
        return importlib.import_module("bootc_installer.defaults.disk")
    finally:
        for name, original in originals.items():
            if original is None:
                sys.modules.pop(name, None)
            else:
                sys.modules[name] = original


class _FakeStyleContext:
    def __init__(self, initial_classes=None):
        self.classes = set(initial_classes or [])

    def has_class(self, name):
        return name in self.classes

    def add_class(self, name):
        self.classes.add(name)

    def remove_class(self, name):
        self.classes.discard(name)


class _FakeExpandRow:
    def __init__(self, initial_classes=None):
        self._style = _FakeStyleContext(initial_classes)

    def get_style_context(self):
        return self._style


class _FakeErrorRow:
    def __init__(self):
        self.visible = None
        self.description = None

    def set_visible(self, value):
        self.visible = value

    def set_description(self, value):
        self.description = value


class TestBootcDefaultDiskShouldShow(unittest.TestCase):
    def setUp(self):
        self.mod = _import_disk_fresh()

    def test_should_show_always_returns_true(self):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        cases = [
            {"disk_count": 0},
            {"disk_count": 1},
            {"disk_count": 2},
            {},
        ]

        for context in cases:
            with self.subTest(context=context):
                self.assertIs(obj.should_show(context), True)


class TestTooSmallDiskRows(unittest.TestCase):
    def setUp(self):
        self.mod = _import_disk_fresh()

    @staticmethod
    def _disk(name, path, size_label, size_gb):
        return types.SimpleNamespace(
            display_name=name, disk=path, pretty_size=size_label,
            transport_label="VirtIO", size=size_gb * 1024**3,
        )

    def _populate(self, eligible_disks, small_disks):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        obj.group_disks = _StubWidget()
        setattr(obj, "_BootcDefaultDisk__registry_disks", [])
        setattr(obj, "_BootcDefaultDisk__too_small_rows", [])
        setattr(obj, "_BootcDefaultDisk__no_disks_row", None)
        setattr(obj, "_BootcDefaultDisk__disks", types.SimpleNamespace(
            error=None, all_disks=lambda: eligible_disks, too_small_disks=lambda: small_disks,
        ))
        orig_entry = self.mod.BootcDefaultDiskEntry
        self.mod.BootcDefaultDiskEntry = lambda _parent, d: types.SimpleNamespace(disk=d)
        try:
            obj._populate_disk_group()
        finally:
            self.mod.BootcDefaultDiskEntry = orig_entry
        return obj

    def test_build_too_small_disk_row_is_greyed_out_and_notes_minimum(self):
        row = self.mod.BootcDefaultDisk._build_too_small_disk_row(
            self._disk("VirtIO Block", "/dev/vda", "16 GiB", 16)
        )
        self.assertEqual(row.get_title(), "VirtIO Block")
        for token in ("/dev/vda", "16 GiB", "VirtIO", "50 GiB"):
            self.assertIn(token, row.get_subtitle())
        self.assertFalse(row.get_sensitive())
        self.assertFalse(row.get_activatable())

    def test_populate_disk_group_lists_small_disks_with_eligible_disk(self):
        obj = self._populate(
            [self._disk("Target Disk", "/dev/vdb", "64 GiB", 64)],
            [self._disk("Small Disk", "/dev/vda", "16 GiB", 16)],
        )
        self.assertEqual(len(getattr(obj, "_BootcDefaultDisk__registry_disks")), 1)
        self.assertIsNone(getattr(obj, "_BootcDefaultDisk__no_disks_row"))
        rows = getattr(obj, "_BootcDefaultDisk__too_small_rows")
        self.assertEqual(len(rows), 1)
        self.assertIn("50 GiB", rows[0].get_subtitle())
        self.assertFalse(rows[0].get_sensitive())
        self.assertEqual(len(obj.group_disks._children), 2)

    def test_populate_disk_group_with_only_too_small_disk_explains_and_lists_it(self):
        obj = self._populate([], [self._disk("Small Disk", "/dev/vda", "16 GiB", 16)])
        self.assertEqual(getattr(obj, "_BootcDefaultDisk__registry_disks"), [])
        no_disks_row = getattr(obj, "_BootcDefaultDisk__no_disks_row")
        self.assertIsNotNone(no_disks_row)
        self.assertEqual(no_disks_row.get_title(), "No eligible disks")
        self.assertIn("50 GiB", no_disks_row.get_subtitle())
        rows = getattr(obj, "_BootcDefaultDisk__too_small_rows")
        self.assertEqual(len(rows), 1)
        self.assertFalse(rows[0].get_sensitive())
        self.assertIn("50 GiB", rows[0].get_subtitle())

    def test_populate_disk_group_with_no_disks_shows_no_disks_detected(self):
        obj = self._populate([], [])
        no_disks_row = getattr(obj, "_BootcDefaultDisk__no_disks_row")
        self.assertIsNotNone(no_disks_row)
        self.assertEqual(no_disks_row.get_title(), "No disks detected")
        self.assertEqual(getattr(obj, "_BootcDefaultDisk__too_small_rows"), [])

    def test_populate_disk_group_requires_too_small_disks_method(self):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        obj.group_disks = _StubWidget()
        setattr(obj, "_BootcDefaultDisk__registry_disks", [])
        setattr(obj, "_BootcDefaultDisk__too_small_rows", [])
        setattr(obj, "_BootcDefaultDisk__no_disks_row", None)
        setattr(obj, "_BootcDefaultDisk__disks", types.SimpleNamespace(
            error=None, all_disks=lambda: [],
        ))
        with self.assertRaises(AttributeError):
            obj._populate_disk_group()


class TestNoDiskDoesNotProceed(unittest.TestCase):
    """#154: with no disk detected, nothing may make the page proceed."""

    def setUp(self):
        self.mod = _import_disk_fresh()

    def test_no_partition_recipe_keeps_next_disabled(self):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        setattr(obj, "_BootcDefaultDisk__partition_recipe", None)
        setattr(obj, "_BootcDefaultDisk__fs_tool_ok", True)
        setattr(obj, "_BootcDefaultDisk__use_virtual_disk", False)
        obj.btn_next = MagicMock()
        obj._BootcDefaultDisk__update_next_button()
        obj.btn_next.set_sensitive.assert_called_with(False)

    def test_no_disk_finals_carry_no_disk(self):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        setattr(obj, "_BootcDefaultDisk__partition_recipe", None)
        setattr(obj, "_BootcDefaultDisk__use_virtual_disk", False)
        setattr(obj, "_BootcDefaultDisk__var_disk_selected", None)
        setattr(obj, "_BootcDefaultDisk__get_selected_filesystem", lambda: "xfs")
        obj.hostname_entry = MagicMock()
        obj.hostname_entry.get_text.return_value = "h"
        obj.var_disk_switch = MagicMock()
        obj.var_disk_switch.get_active.return_value = False
        self.assertEqual(obj.get_finals()["disk"], {})

    def test_virtual_disk_image_is_not_a_hardcoded_home(self):
        self.mod.GLib.get_user_cache_dir = lambda: "/home/someone/.cache"
        path = self.mod.BootcDefaultDisk._virtual_disk_img()
        self.assertEqual(path, "/home/someone/.cache/bootc-installer/virtual-disk.img")
        self.assertNotIn("/home/james", path)
        self.assertTrue(path.endswith("bootc-installer/virtual-disk.img"))

    def test_source_no_longer_auto_selects_the_virtual_disk(self):
        src = open(self.mod.__file__, encoding="utf-8").read()
        self.assertNotIn("/var/home/james", src)
        self.assertNotIn("Auto-select virtual disk", src)


class TestSystemDiskChoice(unittest.TestCase):
    """One click on a disk chooses it, and Next is the only way on (#712)."""

    def setUp(self):
        self.mod = _import_disk_fresh()
        self.mod.build_auto_partition_recipe = lambda d: {"auto": {"disk": d.disk}}

    @staticmethod
    def _disk(path, title=None):
        return types.SimpleNamespace(
            disk=path, display_name=title or path, pretty_size="64 GiB",
            transport_label="NVMe", size=1)

    def _page(self):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        obj._BootcDefaultDisk__selected_disks = []
        obj._BootcDefaultDisk__partition_recipe = None
        obj._BootcDefaultDisk__use_virtual_disk = False
        obj._BootcDefaultDisk__fs_tool_ok = True
        obj._BootcDefaultDisk__var_disk_selected = None
        obj.hostname_check = MagicMock(ok=True)
        obj.var_disk_switch = MagicMock()
        obj.var_disk_switch.get_active.return_value = False
        obj.btn_next = MagicMock()
        return obj

    @staticmethod
    def _check(active):
        button = MagicMock()
        button.get_active.return_value = active
        return button

    def test_selecting_a_disk_enables_next(self):
        page = self._page()
        page.on_disk_entry_toggled(self._check(True), self._disk("/dev/vda"))
        self.assertEqual(page._BootcDefaultDisk__partition_recipe, {"auto": {"disk": "/dev/vda"}})
        page.btn_next.set_sensitive.assert_called_with(True)
        # The header button mirrors the sensitivity; the page's own button
        # stays hidden, or the page shows two Next buttons.
        page.btn_next.set_visible.assert_not_called()

    def test_switching_disks_keeps_one_in_either_signal_order(self):
        first, second = self._disk("/dev/vda"), self._disk("/dev/vdb")
        for off_first in (True, False):
            page = self._page()
            page.on_disk_entry_toggled(self._check(True), first)
            events = [(self._check(False), first), (self._check(True), second)]
            for button, disk in events if off_first else reversed(events):
                page.on_disk_entry_toggled(button, disk)
            self.assertEqual(page._BootcDefaultDisk__selected_disks, [second])
            self.assertEqual(page._BootcDefaultDisk__partition_recipe,
                             {"auto": {"disk": "/dev/vdb"}})

    def test_deselecting_clears_the_recipe(self):
        page = self._page()
        disk = self._disk("/dev/vda")
        page.on_disk_entry_toggled(self._check(True), disk)
        page.on_disk_entry_toggled(self._check(False), disk)
        self.assertIsNone(page._BootcDefaultDisk__partition_recipe)
        page.btn_next.set_sensitive.assert_called_with(False)

    def test_disk_rows_are_one_radio_group(self):
        made = []

        def _entry(_parent, d, role="system"):
            made.append(types.SimpleNamespace(disk=d, chk_button=MagicMock()))
            return made[-1]

        self.mod.BootcDefaultDiskEntry = _entry
        page = self._page()
        page._BootcDefaultDisk__registry_disks = []
        page._BootcDefaultDisk__too_small_rows = []
        page._BootcDefaultDisk__disks = types.SimpleNamespace(
            all_disks=lambda: [self._disk("/dev/vda"), self._disk("/dev/vdb")],
            too_small_disks=lambda: [], error=None)
        page.group_disks = MagicMock()
        page._populate_disk_group()
        made[1].chk_button.set_group.assert_called_once_with(made[0].chk_button)

        made.clear()
        page._BootcDefaultDisk__var_registry_disks = []
        page._BootcDefaultDisk__disks.all_disks = lambda: [
            self._disk("/dev/vdb"), self._disk("/dev/vdc")]
        page.group_var_disks = MagicMock()
        page.group_var_disk_existing = MagicMock()
        page._BootcDefaultDisk__rebuild_var_disk_picker()
        made[1].chk_button.set_group.assert_called_once_with(made[0].chk_button)

    def test_row_names_the_disk_without_repeating_the_path(self):
        self.mod.BootcDefaultDiskEntry.chk_button = MagicMock()
        parent = MagicMock()
        named = self.mod.BootcDefaultDiskEntry(parent, self._disk("/dev/vda", "Samsung 870"))
        self.assertEqual(named.get_title(), "Samsung 870")
        self.assertEqual(named.get_subtitle(), "64 GiB · NVMe · /dev/vda")
        unnamed = self.mod.BootcDefaultDiskEntry(parent, self._disk("/dev/vda"))
        self.assertEqual(unnamed.get_title(), "/dev/vda")
        self.assertEqual(unnamed.get_subtitle(), "64 GiB · NVMe")


class TestBootcDefaultDiskGetFinals(unittest.TestCase):
    def setUp(self):
        self.mod = _import_disk_fresh()

    def _make_obj(
        self,
        *,
        partition_recipe=None,
        filesystem="xfs",
        hostname="myhost",
        use_virtual_disk=False,
        var_disk_active=False,
        var_disk_selected=None,
        keep_visible=False,
        keep_active=False,
        loop_device=None,
    ):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        setattr(obj, "_BootcDefaultDisk__partition_recipe", partition_recipe)
        setattr(obj, "_BootcDefaultDisk__use_virtual_disk", use_virtual_disk)
        setattr(obj, "_BootcDefaultDisk__var_disk_selected", var_disk_selected)
        setattr(obj, "_BootcDefaultDisk__get_selected_filesystem", lambda: filesystem)
        if loop_device is not None:
            setattr(obj, "_BootcDefaultDisk__loop_device", loop_device)

        obj.hostname_entry = MagicMock()
        obj.hostname_entry.get_text.return_value = hostname
        obj.var_disk_switch = MagicMock()
        obj.var_disk_switch.get_active.return_value = var_disk_active
        obj.group_var_disk_existing = MagicMock()
        obj.group_var_disk_existing.get_visible.return_value = keep_visible
        obj.var_disk_keep_switch = MagicMock()
        obj.var_disk_keep_switch.get_active.return_value = keep_active
        return obj

    def test_get_finals_sets_xfs_filesystem_and_btrfs_flag_false(self):
        obj = self._make_obj(partition_recipe={"auto": {"disk": "/dev/sda", "size": 100}})

        result = obj.get_finals()

        self.assertEqual(result["disk"]["filesystem"], "xfs")
        self.assertFalse(result["disk"]["btrfsSubvolumes"])
        self.assertEqual(result["hostname"], "myhost")

    def test_get_finals_sets_btrfs_subvolumes_true_for_btrfs(self):
        obj = self._make_obj(
            partition_recipe={"auto": {"disk": "/dev/nvme0n1", "size": 500}},
            filesystem="btrfs",
        )

        result = obj.get_finals()

        self.assertEqual(result["disk"]["filesystem"], "btrfs")
        self.assertTrue(result["disk"]["btrfsSubvolumes"])

    def test_get_finals_returns_empty_disk_when_partition_recipe_missing(self):
        obj = self._make_obj(partition_recipe=None)

        result = obj.get_finals()

        self.assertEqual(result["disk"], {})

    def test_get_finals_returns_empty_string_for_blank_hostname(self):
        obj = self._make_obj(hostname="   ")

        result = obj.get_finals()

        self.assertEqual(result["hostname"], "")

    def test_get_finals_includes_var_disk_selection(self):
        var_disk = types.SimpleNamespace(disk="/dev/sdb")
        obj = self._make_obj(
            partition_recipe={"auto": {"disk": "/dev/sda", "size": 100}},
            var_disk_active=True,
            var_disk_selected=var_disk,
            keep_visible=True,
            keep_active=True,
        )

        result = obj.get_finals()

        self.assertEqual(
            result["var_disk"],
            {"disk": "/dev/sdb", "keep_existing": True},
        )

    def test_get_finals_disables_var_disk_keep_existing_when_row_hidden(self):
        var_disk = types.SimpleNamespace(disk="/dev/sdb")
        obj = self._make_obj(
            partition_recipe={"auto": {"disk": "/dev/sda", "size": 100}},
            var_disk_active=True,
            var_disk_selected=var_disk,
            keep_visible=False,
            keep_active=True,
        )

        result = obj.get_finals()

        self.assertFalse(result["var_disk"]["keep_existing"])

    def test_get_finals_includes_virtual_disk_details(self):
        self.mod.GLib.get_user_cache_dir = lambda: "/home/someone/.cache"
        obj = self._make_obj(
            partition_recipe={"auto": {"disk": "/dev/loop0", "size": 0}},
            use_virtual_disk=True,
            loop_device="/dev/loop0",
        )

        result = obj.get_finals()

        self.assertEqual(result["virtual_disk_img"], self.mod.BootcDefaultDisk._virtual_disk_img())
        self.assertEqual(result["virtual_disk_loop"], "/dev/loop0")


class TestBootcDefaultDiskAutoPartitionRecipe(unittest.TestCase):
    def setUp(self):
        self.mod = _import_disk_fresh()

    def test_set_auto_partition_recipe_populates_expected_keys(self):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        update_next_button = MagicMock()
        setattr(obj, "_BootcDefaultDisk__update_next_button", update_next_button)
        disk = types.SimpleNamespace(disk="/dev/nvme0n1", size=500, pretty_size="500 GB")

        obj._set_auto_partition_recipe(disk)

        self.assertEqual(
            getattr(obj, "_BootcDefaultDisk__partition_recipe"),
            {
                "auto": {
                    "disk": "/dev/nvme0n1",
                    "pretty_size": "500 GB",
                    "size": 500,
                    "model": "",
                    "removable": False,
                    "vgs_to_remove": [],
                    "pvs_to_remove": [],
                }
            },
        )
        update_next_button.assert_called_once_with()


class TestBootcDefaultDiskAutoSelectSingleDisk(unittest.TestCase):
    def setUp(self):
        self.mod = _import_disk_fresh()

    def _make_obj(self, all_disks_side_effect):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        setattr(obj, "_BootcDefaultDisk__disks", MagicMock())
        getattr(obj, "_BootcDefaultDisk__disks").all_disks.side_effect = all_disks_side_effect
        setattr(obj, "_BootcDefaultDisk__selected_disks", [])
        setattr(obj, "_BootcDefaultDisk__registry_disks", [])
        setattr(obj, "_BootcDefaultDisk__use_virtual_disk", True)
        setattr(obj, "_BootcDefaultDisk__update_next_button", MagicMock())
        return obj

    def test_auto_select_single_disk_returns_false_when_no_disks_exist(self):
        obj = self._make_obj([[], []])

        result = obj.auto_select_single_disk()

        self.assertFalse(result)

    def test_auto_select_single_disk_returns_false_when_multiple_disks_exist(self):
        disk1 = types.SimpleNamespace(disk="/dev/sda", size=100)
        disk2 = types.SimpleNamespace(disk="/dev/sdb", size=200)
        obj = self._make_obj([[disk1, disk2]])

        result = obj.auto_select_single_disk()

        self.assertFalse(result)

    def test_auto_select_single_disk_selects_the_only_installable_disk(self):
        disk = types.SimpleNamespace(disk="/dev/nvme0n1", size=500, pretty_size="500 GB")
        obj = self._make_obj([[disk]])

        result = obj.auto_select_single_disk()

        self.assertTrue(result)
        self.assertEqual(getattr(obj, "_BootcDefaultDisk__selected_disks"), [disk])
        self.assertFalse(getattr(obj, "_BootcDefaultDisk__use_virtual_disk"))
        self.assertEqual(
            getattr(obj, "_BootcDefaultDisk__partition_recipe")["auto"]["disk"],
            "/dev/nvme0n1",
        )


class TestBootcDefaultDiskRefreshFromImageStep(unittest.TestCase):
    def setUp(self):
        self.mod = _import_disk_fresh()

    def _make_obj(self, current_hostname, finals):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        image_step = MagicMock()
        image_step.get_finals.return_value = finals
        window = types.SimpleNamespace(image_step=image_step)
        setattr(obj, "_BootcDefaultDisk__window", window)
        setattr(obj, "_BootcDefaultDisk__setup_filesystem_row", MagicMock())
        setattr(obj, "_BootcDefaultDisk__update_var_disk_offer", MagicMock())
        obj.hostname_entry = MagicMock()
        obj.hostname_entry.get_text.return_value = current_hostname
        return obj

    def test_refresh_from_image_step_updates_the_var_disk_offer(self):
        obj = self._make_obj("", {"composefs_backend": True})
        obj._BootcDefaultDisk__refresh_from_image_step()
        getattr(obj, "_BootcDefaultDisk__update_var_disk_offer").assert_called_once_with()
        self.assertEqual(getattr(obj, "_BootcDefaultDisk__image_finals"), {"composefs_backend": True})


    def test_refresh_from_image_step_applies_default_hostname_to_empty_entry(self):
        obj = self._make_obj("", {"default_hostname": "bluefin", "supported_filesystems": ["xfs", "btrfs"]})

        obj._BootcDefaultDisk__refresh_from_image_step()

        # Code appends hardware suffix from Systeminfo.generate_hostname() ("generated-host" → suffix "host")
        obj.hostname_entry.set_text.assert_called_once_with("bluefin-host")
        getattr(obj, "_BootcDefaultDisk__setup_filesystem_row").assert_called_once_with(["xfs", "btrfs"])

    def test_empty_filesystem_list_falls_back_to_btrfs(self):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        obj.filesystem_row = MagicMock()
        setattr(obj, "_BootcDefaultDisk__check_fs_tool", MagicMock())
        getattr(obj, "_BootcDefaultDisk__setup_filesystem_row")([])
        obj.filesystem_row.get_visible.return_value = False
        self.assertEqual(getattr(obj, "_BootcDefaultDisk__get_selected_filesystem")(), "btrfs")

    def test_refresh_from_image_step_preserves_custom_hostname(self):
        obj = self._make_obj("custom-host", {"default_hostname": "bluefin", "supported_filesystems": ["xfs"]})

        obj._BootcDefaultDisk__refresh_from_image_step()

        obj.hostname_entry.set_text.assert_not_called()
        getattr(obj, "_BootcDefaultDisk__setup_filesystem_row").assert_called_once_with(["xfs"])


class TestBootcDefaultDiskVarDiskOffer(unittest.TestCase):
    """#252: fisherman refuses a varDisk on composefs, so the page turns
    the switch off and says why, before the install starts."""

    def setUp(self):
        self.mod = _import_disk_fresh()

    def _make_obj(self, finals, filesystem, active):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        setattr(obj, "_BootcDefaultDisk__window", None)
        setattr(obj, "_BootcDefaultDisk__image_finals", finals)
        setattr(obj, "_BootcDefaultDisk__get_selected_filesystem", lambda: filesystem)
        obj.var_disk_switch = MagicMock()
        obj.var_disk_switch.get_active.return_value = active
        return obj

    def test_composefs_turns_the_switch_off_and_says_why(self):
        obj = self._make_obj({"composefs_backend": True}, "ext4", True)
        obj._BootcDefaultDisk__update_var_disk_offer()
        obj.var_disk_switch.set_active.assert_called_once_with(False)
        obj.var_disk_switch.set_sensitive.assert_called_once_with(False)
        subtitle = obj.var_disk_switch.set_subtitle.call_args[0][0]
        self.assertIn("/var", subtitle)

    def test_zfs_turns_the_switch_off(self):
        obj = self._make_obj({"composefs_backend": False}, "zfs", False)
        obj._BootcDefaultDisk__update_var_disk_offer()
        obj.var_disk_switch.set_active.assert_not_called()
        obj.var_disk_switch.set_sensitive.assert_called_once_with(False)

    def test_ostree_offers_the_switch(self):
        obj = self._make_obj({"composefs_backend": False}, "xfs", True)
        obj._BootcDefaultDisk__update_var_disk_offer()
        obj.var_disk_switch.set_active.assert_not_called()
        obj.var_disk_switch.set_sensitive.assert_called_once_with(True)
        obj.var_disk_switch.set_subtitle.assert_called_once_with("")


class TestBootcDefaultDiskRetranslate(unittest.TestCase):
    def setUp(self):
        self.mod = _import_disk_fresh()

    def test_retranslate_updates_every_blueprint_string(self):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        obj.page_header = types.SimpleNamespace(title="", subtitle="")
        for attr in (
            "battery_banner",
            "group_system",
            "filesystem_row",
            "group_device_name",
            "hostname_entry",
            "group_var_disk_option",
            "var_disk_switch",
            "group_var_disks",
            "var_disk_keep_row",
            "btn_next",
            "btn_exit",
        ):
            setattr(obj, attr, MagicMock())
        obj.var_disk_switch.get_active.return_value = False

        with unittest.mock.patch.object(self.mod, "_", side_effect=lambda s: f"DE:{s}"):
            obj.retranslate()

        self.assertEqual(obj.page_header.title, "DE:Install Location")
        self.assertEqual(
            obj.page_header.subtitle,
            "DE:Select the disk where you want to install. All data on the selected disk will be permanently erased.",
        )
        obj.battery_banner.set_title.assert_called_once_with(
            "DE:Computer is not plugged in — connect power before installing"
        )
        obj.group_system.set_title.assert_called_once_with("DE:System")
        obj.filesystem_row.set_title.assert_called_once_with("DE:Root Filesystem")
        obj.group_device_name.set_title.assert_called_once_with("DE:Device Name")
        obj.group_device_name.set_description.assert_called_once_with(
            "DE:Choose a unique name to identify this computer on your network."
        )
        obj.hostname_entry.set_title.assert_called_once_with("DE:Hostname")
        obj.group_var_disk_option.set_title.assert_called_once_with(
            "DE:Data disk (/var) — optional"
        )
        obj.group_var_disk_option.set_description.assert_called_once_with(
            "DE:Use a second disk for home directories, applications, and containers. You can reinstall the OS without losing your data."
        )
        obj.var_disk_switch.set_title.assert_called_once_with(
            "DE:Use a separate data disk"
        )
        obj.group_var_disks.set_title.assert_called_once_with("DE:Select data disk")
        obj.var_disk_keep_row.set_title.assert_called_once_with("DE:Keep existing data")
        obj.var_disk_keep_row.set_subtitle.assert_called_once_with(
            "DE:Mount the disk as-is — files in /var will be preserved"
        )
        obj.btn_next.set_tooltip_text.assert_called_once_with("DE:Next")
        obj.btn_exit.set_tooltip_text.assert_called_once_with("DE:Exit installer")


class TestBootcDefaultDiskRetranslateCodeBuiltText(unittest.TestCase):
    """Text that the page sets in code must follow a language switch too."""

    def setUp(self):
        self.mod = _import_disk_fresh()

    def _page(self):
        obj = self.mod.BootcDefaultDisk.__new__(self.mod.BootcDefaultDisk)
        obj.page_header = types.SimpleNamespace(title="", subtitle="")
        for attr in (
            "battery_banner", "group_system", "filesystem_row", "group_device_name",
            "hostname_entry", "group_var_disk_option", "var_disk_switch",
            "group_var_disks", "var_disk_keep_row", "btn_next",
            "btn_exit", "fs_tool_error_banner",
        ):
            setattr(obj, attr, MagicMock())
        obj.var_disk_switch.get_active.return_value = False
        return obj

    def _retranslate(self, obj):
        with unittest.mock.patch.object(self.mod, "_", side_effect=lambda s: f"DE:{s}"):
            obj.retranslate()

    def test_empty_state_too_small_and_virtual_rows(self):
        disk = types.SimpleNamespace(
            display_name="Small", disk="/dev/vda", pretty_size="16 GiB", transport_label="")
        for error, small, title in (
            (None, [disk], "DE:No eligible disks"),
            (None, [], "DE:No disks detected"),
            ("lsblk failed", [], "DE:Could not detect disks"),
        ):
            with self.subTest(title=title):
                obj = self._page()
                obj._BootcDefaultDisk__disks = types.SimpleNamespace(
                    error=error, too_small_disks=lambda small=small: small)
                obj._BootcDefaultDisk__no_disks_row = _StubWidget()
                rows = [obj._build_too_small_disk_row(d) for d in small]
                obj._BootcDefaultDisk__too_small_rows = rows
                obj._BootcDefaultDisk__virtual_row = _StubWidget()

                self._retranslate(obj)

                empty = obj._BootcDefaultDisk__no_disks_row
                self.assertEqual(empty.get_title(), title)
                if error:
                    self.assertEqual(empty.get_subtitle(), error)
                else:
                    self.assertTrue(empty.get_subtitle().startswith("DE:Connect a disk"))
                for row in rows:
                    self.assertIn("DE:Minimum 50 GiB required", row.get_subtitle())
                virtual = obj._BootcDefaultDisk__virtual_row
                self.assertEqual(virtual.get_title(), "DE:Virtual disk (for VMs / testing)")
                self.assertTrue(virtual.get_subtitle().startswith("DE:Creates a 50G"))

    def test_filesystem_choices_keep_the_selection_and_the_var_disk(self):
        obj = self._page()
        obj._BootcDefaultDisk__filesystem_options = ["xfs", "btrfs"]
        obj.filesystem_row.get_selected.return_value = 1
        obj.filesystem_row.get_visible.return_value = True
        # GTK notifies "selected" while the model is replaced.
        obj.filesystem_row.set_model.side_effect = (
            lambda _model: obj._BootcDefaultDisk__on_filesystem_changed(obj.filesystem_row, None))
        models = []
        self.mod.Gtk.StringList = types.SimpleNamespace(
            new=lambda labels: models.append(labels) or labels)

        with unittest.mock.patch.object(
                self.mod.disk_host, "fs_tool_available", return_value=False), \
                unittest.mock.patch.object(
                    obj, "_BootcDefaultDisk__update_next_button", create=True):
            self._retranslate(obj)

        self.assertEqual(models, [["XFS", "DE:Btrfs (with subvolumes)"]])
        obj.filesystem_row.set_selected.assert_called_once_with(1)
        self.assertTrue(obj.filesystem_row.set_subtitle.call_args[0][0].startswith(
            "DE:Install the"))
        self.assertTrue(obj.fs_tool_error_banner.set_title.call_args[0][0].startswith(
            "DE:Missing host tool"))
        obj.var_disk_switch.set_active.assert_not_called()

    def test_open_var_disk_picker_description_keeps_the_picked_disk(self):
        for entries, start in (([object()], "DE:Select the disk for /var"),
                               ([], "DE:There is no other disk")):
            with self.subTest(start=start):
                obj = self._page()
                obj.var_disk_switch.get_active.return_value = True
                obj._BootcDefaultDisk__var_registry_disks = entries
                picked = obj._BootcDefaultDisk__var_disk_selected = object()

                self._retranslate(obj)

                self.assertTrue(
                    obj.group_var_disks.set_description.call_args[0][0].startswith(start))
                self.assertIs(obj._BootcDefaultDisk__var_disk_selected, picked)


if __name__ == "__main__":
    unittest.main()
