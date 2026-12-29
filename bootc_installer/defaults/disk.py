# disk.py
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
#
# Class overview (all are GTK widget subclasses — kept in one file due to
# tight coupling; extract only if they grow independent):
#
#   BootcDefaultDiskEntry      — single disk item row (auto-select list)
#   BootcDefaultDiskConfirmModal — confirmation modal before the install
#   BootcDefaultDisk           — main disk wizard step (whole-disk install)

import pathlib
from gettext import gettext as _
import logging
import os

from gi.repository import Adw, GLib, Gtk

from bootc_installer.core.disks import DisksManager
from bootc_installer.core.system import Systeminfo
from bootc_installer.utils import copy as copy_text
from bootc_installer.utils.field_check import FieldCheck
from bootc_installer.defaults import disk_host
from bootc_installer.defaults.disk_plan import (
    build_auto_partition_recipe,
    build_disk_finals,
    PAGE_FILESYSTEMS,
    disk_page_ready,
    filesystem_options,
    var_disk_offered,
)

logger = logging.getLogger("Installer::Disk")


# ── Disk list row ──────────────────────────────────────────────────────────────

@Gtk.Template(resource_path="/org/bootcinstaller/Installer/gtk/widget-disk.ui")
class BootcDefaultDiskEntry(Adw.ActionRow):
    __gtype_name__ = "BootcDefaultDiskEntry"

    chk_button = Gtk.Template.Child()

    def __init__(self, parent, disk, role="system", **kwargs):
        super().__init__(**kwargs)
        self.__parent = parent
        self.__disk = disk
        # fisherman's disk (shared/probe/README.md): the model (the path when
        # unknown), then the path, fisherman's size label and the bus.
        self.set_title(disk.display_name)
        bits = [disk.disk, disk.pretty_size, getattr(disk, "transport_label", "")]
        self.set_subtitle(" · ".join(b for b in bits if b))

        callback = (
            self.__parent.on_var_disk_entry_toggled
            if role == "var"
            else self.__parent.on_disk_entry_toggled
        )
        self.chk_button.connect("toggled", callback, self.disk)

    @property
    def is_active(self):
        if self.chk_button.get_active():
            return True

    @property
    def disk(self):
        return self.__disk

    @property
    def disk_block(self):
        return self.__partition.disk_block


# ── Install confirmation modal ────────────────────────────────────────────────

@Gtk.Template(resource_path="/org/bootcinstaller/Installer/gtk/dialog-disk-confirm.ui")
class BootcDefaultDiskConfirmModal(Adw.Dialog):
    __gtype_name__ = "BootcDefaultDiskConfirmModal"

    btn_cancel = Gtk.Template.Child()
    btn_apply = Gtk.Template.Child()
    status_page = Gtk.Template.Child()
    group_partitions = Gtk.Template.Child()

    def __init__(self, window, partition_recipe, **kwargs):
        super().__init__(**kwargs)
        self.__window = window
        self.set_title(_("Confirm Changes"))
        self.btn_cancel.set_label(_("Cancel"))
        self.btn_apply.set_label(_("Confirm Changes"))
        if getattr(self, "status_page", None) is not None:
            self.status_page.set_title(_("Confirm Changes"))
            self.status_page.set_description(
                _("The following changes will be made to your disk. Please review them carefully.")
            )

        # signals
        self.btn_cancel.connect("clicked", self.__on_btn_cancel_clicked)
        self.btn_apply.connect("clicked", self.__on_btn_apply_clicked)

        # The only layout the wizard makes is the automatic one: the whole
        # disk. Manual partitioning was never reachable and is gone (#312).
        auto = partition_recipe.get("auto") if isinstance(partition_recipe, dict) else None
        if not isinstance(auto, dict):
            return
        entry = Adw.ActionRow()
        entry.set_title(auto["disk"])
        entry.set_subtitle(_("Entire disk will be used."))
        self.group_partitions.add(entry)
        for vg in auto.get("vgs_to_remove", []):
            entry = Adw.ActionRow()
            entry.set_title(_("LVM volume group: %s") % vg)
            entry.set_subtitle(_("Volume group will be removed."))
            self.group_partitions.add(entry)
        for pv in auto.get("pvs_to_remove", []):
            entry = Adw.ActionRow()
            entry.set_title(_("LVM physical volume: %s") % pv)
            entry.set_subtitle(_("Physical volume will be removed."))
            self.group_partitions.add(entry)

    def __on_btn_cancel_clicked(self, widget):
        self.close()

    def __on_btn_apply_clicked(self, widget):
        self.__window.next()
        self.force_close()


# ── Main disk wizard step ──────────────────────────────────────────────────────

@Gtk.Template(resource_path="/org/bootcinstaller/Installer/gtk/default-disk.ui")
class BootcDefaultDisk(Adw.Bin):
    __gtype_name__ = "BootcDefaultDisk"

    page_header = Gtk.Template.Child()
    btn_next = Gtk.Template.Child()
    btn_auto = Gtk.Template.Child()
    btn_exit = Gtk.Template.Child()
    group_disks = Gtk.Template.Child()
    group_system = Gtk.Template.Child()
    filesystem_row = Gtk.Template.Child()
    fs_tool_error_banner = Gtk.Template.Child()
    group_device_name = Gtk.Template.Child()
    hostname_entry = Gtk.Template.Child()
    group_var_disk_option = Gtk.Template.Child()
    var_disk_switch = Gtk.Template.Child()
    group_var_disks = Gtk.Template.Child()
    group_var_disk_existing = Gtk.Template.Child()
    battery_banner = Gtk.Template.Child()
    var_disk_keep_row = Gtk.Template.Child()
    var_disk_keep_switch = Gtk.Template.Child()

    _VIRTUAL_DISK_SIZE = "50G"
    # True while retranslate() replaces the filesystem model: the row then
    # reports a selection that the user did not make.
    _relabelling_filesystems = False

    def __init__(self, window, distro_info, key, step, **kwargs):
        super().__init__(**kwargs)
        self.__window = window
        self.__distro_info = distro_info
        self.__key = key
        self.__step = step
        self.delta = False
        self.__registry_disks = []
        self.__too_small_rows = []
        self.__selected_disks = []
        self.__disks = DisksManager()
        self.__partition_recipe = None
        self.__selected_disks_sum = 0
        self.__use_virtual_disk = False
        self.__fs_tool_ok = True  # optimistic default; updated by __check_fs_tool
        self.__var_disk_selected = None  # Disk object for the optional /var disk
        self.__var_registry_disks = []   # BootcDefaultDiskEntry rows for var picker
        self.__no_disks_row = None

        self._populate_disk_group()

        # The virtual disk is a developer aid for testing in a VM. It is only
        # offered when BOOTC_VIRTUAL_DISK names a loop device set up outside
        # the sandbox; on a real machine it would install into a file in the
        # live session, which is never what a user wants.
        self.__virtual_check = None
        if os.environ.get("BOOTC_VIRTUAL_DISK"):
            self.__virtual_row = self.__build_virtual_disk_row()
            self.group_disks.add(self.__virtual_row)

        # The hostname rule is fisherman's (`fisherman validate --json
        # --partial -`). This page used to accept any text and only strip
        # whitespace, so "my_pc" reached the installed /etc/hostname.
        self.hostname_message = Gtk.Label(xalign=0, wrap=True, margin_top=6)
        self.hostname_message.add_css_class("error")
        hostname_group = self.hostname_entry.get_ancestor(Adw.PreferencesGroup)
        if hostname_group is not None:
            hostname_group.add(self.hostname_message)
        self.hostname_check = FieldCheck(
            window, self.hostname_entry, "hostname",
            lambda text: {"hostname": text.strip()},
            self.hostname_message, on_change=self.__on_hostname_checked)

        self.btn_next.connect("clicked", self.__on_btn_next_clicked)
        self.btn_auto.connect("clicked", self.__on_auto_clicked)
        self.btn_exit.connect("clicked", self.__on_btn_exit_clicked)
        self.var_disk_switch.connect("notify::active", self.__on_var_disk_switch_toggled)

        # Populate filesystem picker and hostname from the selected image's metadata.
        # We do the initial setup now, but also refresh when this page becomes active
        # (image selection happens on the previous step, so __init__ runs too early).
        self.__filesystem_options = list(PAGE_FILESYSTEMS)
        self.__image_finals = None
        self.__window.carousel.connect("page-changed", self.__on_carousel_page_changed)
        self.__refresh_from_image_step()
        self.__set_default_hostname()
        self.auto_select_single_disk()

        self.__check_battery()

    def __on_hostname_checked(self):
        self.__update_next_button()
        self.__update_action_buttons()

    def __on_carousel_page_changed(self, carousel, idx):
        if carousel.get_nth_page(idx) is self:
            self.__refresh_from_image_step()
            self.__check_battery()

    def __set_default_hostname(self):
        """Seed the hostname field with a hardware-derived name when no image
        step has provided a better default, so users see a unique, meaningful
        value rather than the generic 'localhost' placeholder."""
        current = self.hostname_entry.get_text().strip()
        if current not in ("", "localhost"):
            return
        try:
            generated = Systeminfo.generate_hostname()
            if generated:
                self.hostname_entry.set_text(generated)
        except Exception:
            logger.debug("Could not generate hostname", exc_info=True)

    def __check_battery(self):
        on_battery = False
        try:
            for supply in pathlib.Path("/sys/class/power_supply").iterdir():
                supply_type_file = supply / "type"
                if not supply_type_file.exists():
                    continue

                try:
                    supply_type = supply_type_file.read_text().strip()
                except OSError:
                    continue

                if supply_type not in ("Mains", "UPS"):
                    continue

                online_file = supply / "online"
                if not online_file.exists():
                    continue

                try:
                    if online_file.read_text().strip() == "0":
                        on_battery = True
                        break
                except OSError:
                    continue
        except Exception:
            logger.debug("Failed to determine power state", exc_info=True)

        self.battery_banner.set_revealed(on_battery)

    def __refresh_from_image_step(self):
        """Re-read image metadata and update filesystem picker and hostname."""
        image_step = getattr(self.__window, "image_step", None)
        if image_step is None:
            return
        finals = image_step.get_finals()
        if not isinstance(finals, dict):
            finals = {}
        supported = finals.get("supported_filesystems") or []
        # The filesystem that is selected before the user picks one: the
        # leaf's `filesystem`, not the first of the list.
        self.__filesystem_default_index = filesystem_options(finals)[1]
        default_hostname = finals.get("default_hostname") or ""
        if not isinstance(default_hostname, str):
            default_hostname = ""
        current = self.hostname_entry.get_text().strip()
        if default_hostname and current in ("", "localhost"):
            # Append a short hardware-derived suffix so the default hostname is
            # unique per machine (e.g. "bluefin-a7c3" instead of "bluefin").
            try:
                generated = Systeminfo.generate_hostname()
                suffix = generated.rsplit("-", 1)[-1] if "-" in generated else generated[-4:]
                unique_hostname = f"{default_hostname}-{suffix}"
            except Exception:
                unique_hostname = default_hostname
            self.hostname_entry.set_text(unique_hostname)
        self.__image_finals = finals
        self.__setup_filesystem_row(supported)
        self.__update_var_disk_offer()

    def __update_var_disk_offer(self):
        """Turn the /var disk switch off, and say why, when fisherman would
        refuse a varDisk for this image or filesystem (#252)."""
        finals = self.__image_finals
        offered = var_disk_offered(finals, self.__get_selected_filesystem())
        if not offered and self.var_disk_switch.get_active():
            self.var_disk_switch.set_active(False)
        self.var_disk_switch.set_sensitive(offered)
        self.var_disk_switch.set_subtitle(
            "" if offered else copy_text.text(getattr(self, "_BootcDefaultDisk__window", None),
                                              "validate_var_disk_unsupported_composefs"))

    # Maps filesystem type → (required tool, package name)
    _FS_TOOLS = disk_host.FS_TOOLS

    def __setup_filesystem_row(self, filesystems):
        """Show a filesystem picker when the selected image supports multiple rootfs types."""
        self.__filesystem_options = filesystems if filesystems else list(PAGE_FILESYSTEMS)
        if len(self.__filesystem_options) <= 1:
            self.filesystem_row.set_visible(False)
            self.__check_fs_tool(self.__filesystem_options[0] if self.__filesystem_options else PAGE_FILESYSTEMS[0])
            return

        self.filesystem_row.set_model(self.__filesystem_model())
        selected = getattr(self, "_BootcDefaultDisk__filesystem_default_index", 0)
        if not 0 <= selected < len(self.__filesystem_options):
            selected = 0
        self.filesystem_row.set_selected(selected)
        self.filesystem_row.set_visible(True)
        self.filesystem_row.connect("notify::selected", self.__on_filesystem_changed)
        self.__check_fs_tool(self.__filesystem_options[selected])

    def __filesystem_model(self):
        # ZFS is experimental in fisherman (no VM test boots it): the
        # branding copy says so.
        labels = {"xfs": "XFS", "btrfs": _("Btrfs (with subvolumes)"),
                  "zfs": copy_text.text(getattr(self, "_BootcDefaultDisk__window", None),
                                        "filesystem_zfs_label") or "ZFS"}
        return Gtk.StringList.new([labels.get(fs, fs.upper()) for fs in self.__filesystem_options])

    def __on_filesystem_changed(self, row, _pspec):
        if self._relabelling_filesystems:
            return
        self.__check_fs_tool(self.__get_selected_filesystem())
        self.__update_var_disk_offer()

    def __check_fs_tool(self, fs):
        """Highlight the filesystem row and block Next if the required mkfs tool is missing."""
        tool, pkg = self._FS_TOOLS.get(fs, (None, None))
        if tool is None:
            self.__fs_tool_ok = True
            self.filesystem_row.remove_css_class("error")
            self.filesystem_row.set_subtitle("")
            self.fs_tool_error_banner.set_visible(False)
            self.__update_next_button()
            return
        available = disk_host.fs_tool_available(tool)
        self.__fs_tool_ok = available
        if available:
            self.filesystem_row.remove_css_class("error")
            self.filesystem_row.set_subtitle("")
            self.fs_tool_error_banner.set_visible(False)
        else:
            self.filesystem_row.add_css_class("error")
            self.filesystem_row.set_subtitle(
                _('Install the "{}" package on the host to use this filesystem').format(pkg)
            )
            self.fs_tool_error_banner.set_title(
                _('Missing host tool: "{}" — install the "{}" package').format(tool, pkg)
            )
            self.fs_tool_error_banner.set_visible(True)
        self.__update_next_button()

    def __update_next_button(self):
        """Enable Next only when a partition recipe exists, the fs tool is
        present and fisherman knows no problem with the hostname."""
        ok = (self.__partition_recipe is not None and self.__fs_tool_ok
              and disk_page_ready(True, self.hostname_check.ok,
                                  self.var_disk_switch.get_active(),
                                  self.__var_disk_selected is not None))
        self.btn_next.set_visible(ok)
        self.btn_next.set_sensitive(ok)

    def __get_selected_filesystem(self):
        if not self.filesystem_row.get_visible():
            return self.__filesystem_options[0] if self.__filesystem_options else PAGE_FILESYSTEMS[0]
        idx = self.filesystem_row.get_selected()
        if 0 <= idx < len(self.__filesystem_options):
            return self.__filesystem_options[idx]
        return PAGE_FILESYSTEMS[0]

    def __on_btn_exit_clicked(self, button):
        self.__window.quit_application()

    @staticmethod
    def _build_too_small_disk_row(disk) -> Adw.ActionRow:
        """Build a greyed-out, non-selectable row for a disk below the 50 GiB minimum."""
        row = Adw.ActionRow()
        row.set_title(disk.display_name)
        row.too_small_disk = disk
        BootcDefaultDisk._label_too_small_disk_row(row)
        row.set_sensitive(False)
        row.set_activatable(False)
        return row

    @staticmethod
    def _label_too_small_disk_row(row):
        disk = row.too_small_disk
        bits = [
            disk.disk,
            disk.pretty_size,
            getattr(disk, "transport_label", ""),
            _("Minimum 50 GiB required"),
        ]
        row.set_subtitle(" · ".join(b for b in bits if b))

    def _populate_disk_group(self):
        """Populate group_disks with eligible disks, an empty-state row if none qualify,
        and any disks excluded as too small."""
        for disk in self.__disks.all_disks():
            entry = BootcDefaultDiskEntry(self, disk)
            self.group_disks.add(entry)
            self.__registry_disks.append(entry)

        too_small_disks = self.__disks.too_small_disks()

        if not self.__registry_disks:
            self.__no_disks_row = Adw.ActionRow()
            self.__label_no_disks_row(too_small_disks)
            self.__no_disks_row.add_prefix(Gtk.Image.new_from_icon_name("dialog-warning-symbolic"))
            self.group_disks.add(self.__no_disks_row)

        for disk in too_small_disks:
            row = self._build_too_small_disk_row(disk)
            self.group_disks.add(row)
            self.__too_small_rows.append(row)

    def __label_no_disks_row(self, too_small_disks):
        if self.__disks.error:
            self.__no_disks_row.set_title(_("Could not detect disks"))
            self.__no_disks_row.set_subtitle(self.__disks.error)
            return
        self.__no_disks_row.set_title(
            _("No eligible disks") if too_small_disks else _("No disks detected")
        )
        self.__no_disks_row.set_subtitle(
            _("Connect a disk of at least 50 GiB to install to. "
              "Nothing can be installed until one is available.")
        )

    def should_show(self, context: dict) -> bool:
        # Always show the disk page so the user sees which disk was chosen
        # (and any disks excluded as too small) before erasing anything.
        return True

    def _set_auto_partition_recipe(self, disk):
        self.__partition_recipe = build_auto_partition_recipe(disk)
        self.__update_next_button()

    def auto_select_single_disk(self):
        disks = self.__disks.all_disks()

        if len(disks) != 1:
            return False

        disk = disks[0]
        self.__use_virtual_disk = False

        if not self.__selected_disks or self.__selected_disks[0].disk != disk.disk:
            matched_entry = next(
                (entry for entry in self.__registry_disks if entry.disk.disk == disk.disk),
                None,
            )
            if matched_entry is not None:
                matched_entry.chk_button.set_active(True)
            else:
                self.__selected_disks = [disk]
                self.__selected_disks_sum = disk.size
                self.__update_action_buttons()

        self._set_auto_partition_recipe(disk)
        logger.info("Auto-selected only installable disk: %s", disk.disk)
        return True

    @property
    def installable_disk_count(self) -> int:
        return len(self.__registry_disks)

    def test_auto_advance(self):
        self.btn_auto.emit("clicked")

    def __select_virtual_disk(self):
        if self.__use_virtual_disk:
            return
        self.__use_virtual_disk = True
        self.__selected_disks = []
        self.__selected_disks_sum = 0
        self.__update_action_buttons()
        if self.__virtual_check is not None:
            self.__virtual_check.set_active(True)
        logger.info("Virtual disk selected")

    def __build_virtual_disk_row(self):
        row = Adw.ActionRow()
        self.__label_virtual_disk_row(row)

        icon = Gtk.Image.new_from_icon_name("computer-symbolic")
        row.add_prefix(icon)

        self.__virtual_check = Gtk.CheckButton()
        row.add_suffix(self.__virtual_check)
        row.set_activatable_widget(self.__virtual_check)

        # Wire activation to the row AND the check button for reliability
        row.connect("activated", self.__on_virtual_row_activated)
        self.__virtual_check.connect("toggled", self.__on_virtual_check_toggled)

        # Deselect virtual row when a real disk row is selected
        for entry in self.__registry_disks:
            entry.chk_button.set_group(self.__virtual_check)

        return row

    def __label_virtual_disk_row(self, row):
        row.set_title(_("Virtual disk (for VMs / testing)"))
        row.set_subtitle(
            _("Creates a %s disk image and attaches it as a loop device") % self._VIRTUAL_DISK_SIZE
        )

    def __on_virtual_row_activated(self, row):
        self.__select_virtual_disk()

    def __on_virtual_check_toggled(self, widget):
        if widget.get_active():
            self.__select_virtual_disk()

    @staticmethod
    def _virtual_disk_img() -> str:
        """Where a virtual disk image is created: the user's cache, not a
        hardcoded home directory."""
        return os.path.join(GLib.get_user_cache_dir(), "bootc-installer", "virtual-disk.img")

    def __setup_loopback(self) -> str | None:
        """Create the disk image and attach it as a loop device. Returns the device path."""
        return disk_host.setup_loop_device(self._virtual_disk_img(), self._VIRTUAL_DISK_SIZE)

    def get_finals(self):
        fs = self.__get_selected_filesystem()
        virtual_disk = None
        if self.__use_virtual_disk:
            virtual_disk = (
                self._virtual_disk_img(),
                getattr(self, "_BootcDefaultDisk__loop_device", None),
            )
        var_disk = None
        if self.var_disk_switch.get_active() and self.__var_disk_selected:
            var_disk = (
                self.__var_disk_selected.disk,
                self.var_disk_keep_switch.get_active()
                if self.group_var_disk_existing.get_visible()
                else False,
            )
        return build_disk_finals(
            self.__partition_recipe,
            fs,
            self.hostname_entry.get_text(),
            virtual_disk=virtual_disk,
            var_disk=var_disk,
        )

    def __on_auto_clicked(self, button):
        if self.__use_virtual_disk:
            loop_dev = self.__setup_loopback()
            if not loop_dev:
                logger.error("Virtual disk setup failed")
                return
            self.__loop_device = loop_dev
            self.__partition_recipe = {
                "auto": {
                    "disk": loop_dev,
                    "pretty_size": self._VIRTUAL_DISK_SIZE,
                    "size": 0,
                    "vgs_to_remove": [],
                    "pvs_to_remove": [],
                }
            }
        else:
            self._set_auto_partition_recipe(self.__selected_disks[0])
        # In test mode skip the confirm modal and advance directly
        if os.environ.get("BOOTC_TEST"):
            self.__window.next()
            return
        self.confirm_partition_changes()

    def __update_action_buttons(self):
        system_disk = len(self.__selected_disks) == 1 or self.__use_virtual_disk
        self.btn_auto.set_sensitive(disk_page_ready(
            system_disk, self.hostname_check.ok,
            self.var_disk_switch.get_active(), self.__var_disk_selected is not None))
        self.__update_next_button()

    def on_disk_entry_toggled(self, widget, disk):
        self.__use_virtual_disk = False
        if widget.get_active():
            self.__selected_disks.append(disk)
            self.__selected_disks_sum += disk.size
        else:
            self.__selected_disks.remove(disk)
            self.__selected_disks_sum -= disk.size
        self.__update_action_buttons()
        # Rebuild var disk picker to exclude newly selected system disk
        if self.var_disk_switch.get_active():
            self.__rebuild_var_disk_picker()

    def __on_var_disk_switch_toggled(self, switch, _param):
        if switch.get_active():
            self.group_var_disks.set_visible(True)
            self.__rebuild_var_disk_picker()
        else:
            self.group_var_disks.set_visible(False)
            self.group_var_disk_existing.set_visible(False)
            self.__var_disk_selected = None
        self.__update_action_buttons()

    def __rebuild_var_disk_picker(self):
        """Repopulate group_var_disks excluding the currently selected system disk."""
        # Remove old entries
        for entry in self.__var_registry_disks:
            self.group_var_disks.remove(entry)
        self.__var_registry_disks.clear()
        self.__var_disk_selected = None
        self.group_var_disk_existing.set_visible(False)

        system_disk = (
            self.__selected_disks[0].disk if self.__selected_disks else None
        )
        for d in self.__disks.all_disks():
            if system_disk and d.disk == system_disk:
                continue
            entry = BootcDefaultDiskEntry(self, d, role="var")
            self.group_var_disks.add(entry)
            self.__var_registry_disks.append(entry)
        self.__describe_var_disk_picker()
        self.__update_action_buttons()

    def __describe_var_disk_picker(self):
        # Say why the page cannot go on until a data disk is chosen, or
        # that there is none to choose (#407).
        self.group_var_disks.set_description(
            _("Select the disk for /var, or turn off “Use a separate data disk”.")
            if self.__var_registry_disks else
            _("There is no other disk. Turn off “Use a separate data disk” to continue."))

    def on_var_disk_entry_toggled(self, widget, disk):
        """Called by BootcDefaultDiskEntry when role='var' and user toggles it."""
        if widget.get_active():
            self.__var_disk_selected = disk
            self.__check_var_disk_existing(disk)
        else:
            self.__var_disk_selected = None
            self.group_var_disk_existing.set_visible(False)
        self.__update_action_buttons()

    def __check_var_disk_existing(self, disk):
        """Detect existing filesystem on disk and show the keep/format toggle.

        When lsblk cannot tell, the toggle is shown with "keep" on, so the
        disk is not formatted unless the user says so.
        """
        existing = disk_host.has_existing_filesystem(disk.disk)
        if disk_host.offer_keep(existing):
            if existing:
                logger.info("Existing filesystem detected on /var disk %s", disk.disk)
            self.group_var_disk_existing.set_visible(True)
            self.var_disk_keep_switch.set_active(True)
        else:
            self.group_var_disk_existing.set_visible(False)

    def __on_btn_next_clicked(self, button):
        self.confirm_partition_changes()

    def confirm_partition_changes(self):
        modal = BootcDefaultDiskConfirmModal(self.__window, self.__partition_recipe)
        modal.present(self.__window)

    def retranslate(self):
        if getattr(self, "page_header", None) is not None:
            self.page_header.title = _("Install Location")
            self.page_header.subtitle = _(
                "Select the disk where you want to install. All data on the selected disk will be permanently erased."
            )
        self.battery_banner.set_title(
            _("Computer is not plugged in — connect power before installing")
        )
        self.group_system.set_title(_("System"))
        self.filesystem_row.set_title(_("Root Filesystem"))
        self.group_device_name.set_title(_("Device Name"))
        self.group_device_name.set_description(
            _("Choose a unique name to identify this computer on your network.")
        )
        self.hostname_entry.set_title(_("Hostname"))
        self.group_var_disk_option.set_title(_("Data disk (/var) — optional"))
        self.group_var_disk_option.set_description(
            _(
                "Use a second disk for home directories, applications, and containers. You can reinstall the OS without losing your data."
            )
        )
        self.var_disk_switch.set_title(_("Use a separate data disk"))
        self.group_var_disks.set_title(_("Select data disk"))
        self.var_disk_keep_row.set_title(_("Keep existing data"))
        self.var_disk_keep_row.set_subtitle(
            _("Mount the disk as-is — files in /var will be preserved")
        )
        self.btn_auto.set_label(_("Use Entire Disk"))
        self.btn_next.set_tooltip_text(_("Next"))
        self.btn_exit.set_tooltip_text(_("Exit installer"))
        self.__retranslate_disk_rows()
        self.__retranslate_filesystem()
        if self.var_disk_switch.get_active():
            self.__describe_var_disk_picker()

    def __retranslate_disk_rows(self):
        too_small = getattr(self, "_BootcDefaultDisk__too_small_rows", [])
        for row in too_small:
            self._label_too_small_disk_row(row)
        if getattr(self, "_BootcDefaultDisk__no_disks_row", None) is not None:
            self.__label_no_disks_row(self.__disks.too_small_disks())
        virtual_row = getattr(self, "_BootcDefaultDisk__virtual_row", None)
        if virtual_row is not None:
            self.__label_virtual_disk_row(virtual_row)

    def __retranslate_filesystem(self):
        """Rename the filesystem choices, the missing-tool warning and the
        /var reason, and keep what the user selected."""
        options = getattr(self, "_BootcDefaultDisk__filesystem_options", None)
        if not options:
            return
        if len(options) > 1:
            selected = self.filesystem_row.get_selected()
            self._relabelling_filesystems = True
            try:
                self.filesystem_row.set_model(self.__filesystem_model())
                self.filesystem_row.set_selected(selected)
            finally:
                self._relabelling_filesystems = False
        self.__check_fs_tool(self.__get_selected_filesystem())
        if getattr(self, "_BootcDefaultDisk__image_finals", None) is not None:
            self.__update_var_disk_offer()
