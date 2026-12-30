"""Setup (encryption), identity and confirm pages (GTK4 + Granite 7).

The XFCE pages of the same names, with the same attributes and behaviour;
only the toolkit changes. The helpers are in pages_base.
"""

import threading

import gi

gi.require_version("Gtk", "4.0")
from bootc_shared import catalog as shared_catalog  # noqa: E402
from bootc_shared import plan as install_plan  # noqa: E402
from bootc_shared import source_check  # noqa: E402
from bootc_shared import validate as fisherman_validate  # noqa: E402
from gi.repository import GLib, GObject, Gtk, Pango  # noqa: E402

from . import core, gates, ui  # noqa: E402
from . import locale as locale_checks  # noqa: E402
from .i18n import _  # noqa: E402
from .pages_base import (  # noqa: E402
    ENCRYPTION_TYPES,
    FILESYSTEMS,
    Page,
    RegionState,
    _warn_row,
    a11y_name,
    encryption_text,
    filesystem_label,
    live_check,
    password_entry,
    problem_label,
    show_problem,
)

__all__ = ["ConfirmPage", "IdDropDown", "IdentityPage", "SetupPage"]


class IdDropDown(Gtk.DropDown):
    """A Gtk.DropDown that keeps an id with each row, the interface of the
    GTK3 ComboBoxText that the setup page used (append, remove_all,
    get_active_id, set_active_id) so the filesystem logic stays as it was.
    Emits "changed" when the selection moves."""

    __gsignals__ = {"changed": (GObject.SignalFlags.RUN_LAST, None, ())}

    def __init__(self):
        super().__init__(model=Gtk.StringList())
        self._ids = []
        self.connect("notify::selected", lambda *_args: self.emit("changed"))

    def remove_all(self):
        self._ids = []
        self.get_model().splice(0, self.get_model().get_n_items(), [])

    def append(self, item_id, text):
        self._ids.append(item_id)
        self.get_model().append(text)

    def ids(self):
        return list(self._ids)

    def get_active_id(self):
        index = self.get_selected()
        if 0 <= index < len(self._ids):
            return self._ids[index]
        return None

    def set_active_id(self, item_id):
        if item_id in self._ids:
            self.set_selected(self._ids.index(item_id))
            return True
        return False


class SetupPage(Page):
    # "Disk encryption" is a keyword of the shared screen contract
    # (shared/walkthrough/parity_report.py). With the old title, "Filesystem
    # and encryption", this page matched nothing and the parity matrix showed
    # XFCE as the one frontend without an encryption screen it plainly has.
    title = _("Disk encryption")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Disk encryption"))
        self.has_tpm = core.has_tpm()

        self.enc_radios = []
        group = None
        for value in ENCRYPTION_TYPES:
            if core.needs_tpm2(value) and not self.has_tpm:
                continue
            # The daemon encrypts the root of each install and refuses `none`
            # (tuna-os/tunaOS run 45639909696): not offered there, as in KDE
            # and COSMIC.
            if value == "none" and core.backend() == "daemon":
                continue
            radio = Gtk.CheckButton(label=encryption_text(value, "_label"))
            if group is None:
                # GTK3 made the first radio of a group active; GTK4 leaves
                # a group with none active until one is chosen.
                group = radio
                radio.set_active(True)
            else:
                radio.set_group(group)
            radio.value = value
            radio.connect("toggled", self._sync)
            self.append(radio)
            sub = Gtk.Label(xalign=0, wrap=True,
                            label=encryption_text(value, "_description"))
            sub.add_css_class(ui.DIM)
            sub.add_css_class("caption")
            sub.set_margin_start(26)
            self.append(sub)
            self.enc_radios.append(radio)

        grid = Gtk.Grid(column_spacing=ui.SPACING_SECTION,
                        row_spacing=ui.SPACING_ITEM, margin_top=ui.SPACING_ITEM)
        self.pass1 = password_entry()
        self.pass2 = password_entry()
        a11y_name(self.pass1, _("Passphrase"))
        a11y_name(self.pass2, _("Confirm passphrase"))
        for e in (self.pass1, self.pass2):
            e.connect("changed", self._sync)
        grid.attach(Gtk.Label(label=_("Passphrase"), xalign=0), 0, 0, 1, 1)
        grid.attach(self.pass1, 1, 0, 1, 1)
        grid.attach(Gtk.Label(label=_("Confirm"), xalign=0), 0, 1, 1, 1)
        grid.attach(self.pass2, 1, 1, 1, 1)
        self.pass_grid = grid
        self.append(grid)
        # fisherman's answer for the encryption and filesystem choice: an
        # empty passphrase, or LUKS on ZFS (encryption.*, filesystem).
        self.problem = None
        self.problem_label = problem_label()
        self.append(self.problem_label)
        self.check = live_check(self._on_checked)
        # Checked from the first visit on: before it, the window has no
        # image selection to take the filesystem from.
        self._entered = False

        adv = Gtk.Expander(label=_("Advanced"))
        # The daemon takes no filesystem: the image decides it.
        adv.set_visible(core.backend() != "daemon")
        advbox = ui.box(Gtk.Orientation.VERTICAL, ui.SPACING_ITEM, ui.SPACING_ITEM)
        self.fs_combo = IdDropDown()
        # Whether the person picked a filesystem. Until they do, the combo
        # follows the selected image's catalog default (on_enter), and that
        # default is what goes in the recipe. The choices are the image's
        # too (`filesystems`, else its one `filesystem`); this frontend's
        # own list is for an image that names neither.
        self._fs_chosen = False
        self._fs_syncing = False
        self._fs_leaf = None
        self._load_filesystems(None)
        self.fs_combo.connect("changed", self._on_fs_changed)
        fsrow = Gtk.Box(spacing=ui.SPACING_ITEM)
        fsrow.append(Gtk.Label(label=_("Filesystem"), xalign=0))
        fsrow.append(self.fs_combo)
        advbox.append(fsrow)
        self.subvol_check = Gtk.CheckButton(
            label=_("Create btrfs subvolumes (@, @home, @snapshots)"))
        advbox.append(self.subvol_check)
        adv.set_child(advbox)
        self.append(adv)
        if core.backend() == "daemon" and self.has_tpm:
            # Sealed to the TPM, with nothing to type.
            for radio in self.enc_radios:
                if radio.value == "tpm2-luks":
                    radio.set_active(True)
        self._sync()

    def _sync(self, *_args):
        self.pass_grid.set_sensitive(core.needs_passphrase(self.enc_type()))
        self.win.refresh_nav()
        if getattr(self, "check", None) is not None and self._entered:
            self.check.submit(self.partial_recipe())

    def partial_recipe(self):
        leaf = self.win.layout_source()
        enc = {"type": self.enc_type()}
        if core.needs_passphrase(enc["type"]):
            enc["passphrase"] = self.pass1.get_text()
        partial = {"filesystem": self.default_filesystem(leaf.filesystem if leaf else ""),
                   "encryption": enc}
        partial.update(core.experimental_for(partial["filesystem"]))
        if leaf is not None and getattr(leaf, "composefs", False):
            # fisherman's filesystem rule depends on it (composefs needs
            # fs-verity), so the page shows the problem before Install.
            partial["composeFsBackend"] = True
        return partial

    def _on_checked(self, problems, error):
        problems = problems or []
        self.problem = next((p for p in problems if p.get("field", "").startswith(
            ("encryption", "filesystem"))), None)
        show_problem(self.problem_label, self.problem)
        self.win.refresh_nav()

    def enc_type(self):
        for r in self.enc_radios:
            if r.get_active():
                return r.value
        return "none"

    def can_continue(self):
        # The passphrase rule (not empty) is fisherman's; that the two
        # entries match is this page's.
        if self.problem is not None:
            return False
        if core.needs_passphrase(self.enc_type()):
            p1, p2 = self.pass1.get_text(), self.pass2.get_text()
            return bool(p1) and p1 == p2
        return True

    def _load_filesystems(self, leaf):
        """Offer the image's filesystems and select its default, without
        counting that as the person's pick."""
        choices = list(getattr(leaf, "filesystems", None) or FILESYSTEMS)
        default = getattr(leaf, "filesystem", "") or core.DEFAULT_FILESYSTEM
        if default not in choices:
            # A leaf that lists choices without the frontend's default, and
            # names no default of its own: its first choice.
            default = choices[0]
        self._fs_syncing = True
        try:
            self.fs_combo.remove_all()
            for fs in choices:
                self.fs_combo.append(fs, filesystem_label(fs))
            self.fs_combo.set_active_id(default)
        finally:
            self._fs_syncing = False

    def _on_fs_changed(self, *_args):
        if not self._fs_syncing:
            self._fs_chosen = True
            self._sync()

    def on_enter(self):
        leaf = self.win.layout_source()
        key = getattr(leaf, "imgref", "") if leaf is not None else ""
        if not self._entered or key != self._fs_leaf:
            # A different image: its filesystems and its default apply. The
            # choice made for the image before it does not carry over.
            self._fs_leaf = key
            self._fs_chosen = False
            self._load_filesystems(leaf)
        self._entered = True
        self.check.submit(self.partial_recipe())

    def default_filesystem(self, leaf_default):
        # Catalog default wins unless the user touched Advanced. This used to
        # be `get_active_id() or leaf_default`, but the combo always had
        # "xfs" active, so the catalog default could never apply.
        if self._fs_chosen:
            return self.fs_combo.get_active_id() or leaf_default or core.DEFAULT_FILESYSTEM
        return leaf_default or core.DEFAULT_FILESYSTEM


class IdentityPage(Page):
    title = _("Name this computer")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Account"))
        # The installed system's language, keyboard and time zone live on
        # the window (RegionState): the region pages own the controls, this
        # page only reads the picks for the recipe.
        self.region = getattr(win, "region", None) or RegionState()
        grid = Gtk.Grid(column_spacing=ui.SPACING_SECTION, row_spacing=ui.SPACING_ITEM)
        # Seeded from the selected image's default_hostname, else the
        # branding's (on_enter), until the person types one.
        self._hostname_edited = False
        self._hostname_syncing = False
        self.hostname = Gtk.Entry(text=core.BRANDING.default_hostname, hexpand=True,
                                  width_chars=28, activates_default=True)
        a11y_name(self.hostname, _("Hostname"))
        self.hostname.connect("changed", self._on_hostname_changed)
        grid.attach(Gtk.Label(label=_("Hostname"), xalign=0), 0, 0, 1, 1)
        grid.attach(self.hostname, 1, 0, 1, 1)
        self.hostname_problem = problem_label()
        grid.attach(self.hostname_problem, 1, 1, 1, 1)
        self.append(grid)

        # The account section: a Granite.HeaderLabel over the form.
        self.user_frame = ui.box(Gtk.Orientation.VERTICAL, ui.SPACING_ITEM)
        self.user_frame.set_margin_top(ui.SPACING_ITEM)
        self.user_frame.append(ui.header_label(_("Your account")))
        ug = Gtk.Grid(column_spacing=ui.SPACING_SECTION, row_spacing=ui.SPACING_ITEM)
        self.username = Gtk.Entry(hexpand=True, width_chars=28, activates_default=True)
        self.fullname = Gtk.Entry(hexpand=True, width_chars=28, activates_default=True)
        # Asked twice, each with a reveal icon: one typo in a single hidden
        # entry made an account nobody could sign in to (#295).
        self.password = password_entry()
        self.password2 = password_entry()
        a11y_name(self.username, _("User name"))
        a11y_name(self.fullname, _("Full name"))
        a11y_name(self.password, _("Password"))
        a11y_name(self.password2, _("Confirm password"))
        for i, (lbl, entry) in enumerate(((_("Username"), self.username),
                                          (_("Full name"), self.fullname),
                                          (_("Password"), self.password),
                                          (_("Confirm password"), self.password2))):
            ug.attach(Gtk.Label(label=lbl, xalign=0), 0, i * 2, 1, 1)
            ug.attach(entry, 1, i * 2, 1, 1)
            entry.connect("changed", self._on_account_changed)
        self.username_problem = problem_label()
        ug.attach(self.username_problem, 1, 1, 1, 1)
        self.password_problem = problem_label()
        self.password_problem.set_text(_("The passwords do not match."))
        ug.attach(self.password_problem, 1, 7, 1, 1)
        self.user_frame.append(ug)
        self.append(self.user_frame)

        # Automatic sign-in (spec account inputs): the daemon stores it
        # over ConfigureTarget. The recipe schema has no such key, so the
        # box shows on the daemon backend only.
        self.autologin = Gtk.CheckButton(label=_("Sign in automatically"))
        self.autologin.set_visible(False)
        self.autologin.connect(
            "toggled", self._on_autologin_toggled)
        self.append(self.autologin)

        # The hostname and username rules are fisherman's
        # (`fisherman validate --json --partial -`). The hostname used to be
        # a single-label pattern here with no length limit, and the username
        # was not checked at all, so "root" failed after the OS was on disk.
        self.problems = {}
        self.check = live_check(self._on_checked)
        for entry in (self.hostname, self.username):
            entry.connect("changed", lambda *_args: self.check.submit(self.partial_recipe()))

    def partial_recipe(self):
        partial = {"hostname": self.hostname.get_text()}
        if self.win.needs_user_creation():
            partial["user"] = {"username": self.username.get_text()}
        if core.backend() == "daemon":
            partial["autologin"] = self.region.autologin
        return partial

    def region_choices(self):
        """The picks as build_recipe() takes them: "" for "keep"."""
        return {"locale": self.region.locale,
                "keyboard_layout": self.region.keyboard_layout,
                "timezone": self.region.timezone}

    def region_fields(self):
        """The recipe's `locale`, `keyboard` and `timezone`: only the ones
        the person picked."""
        return core.region_fields(**self.region_choices())

    def _on_checked(self, problems, error):
        problems = problems or []
        self.problems = {f: next((p for p in problems if p.get("field") == f), None)
                         for f in ("hostname", "user.username")}
        show_problem(self.hostname_problem, self.problems["hostname"])
        show_problem(self.username_problem, self.problems["user.username"])
        self.win.refresh_nav()

    def _on_autologin_toggled(self, _button):
        self.region.autologin = self.autologin.get_active()
        self.check.submit(self.partial_recipe())

    def passwords_match(self):
        return self.password.get_text() == self.password2.get_text()

    def _on_account_changed(self, *_args):
        # The mismatch line shows once the confirmation has something in it.
        self.password_problem.set_visible(
            bool(self.password2.get_text()) and not self.passwords_match())
        self.win.refresh_nav()

    def _on_hostname_changed(self, *_args):
        if not self._hostname_syncing:
            self._hostname_edited = True

    def seed_hostname(self):
        """Show the selected image's default hostname until the person has
        typed one (shared/catalog/README.md, "Hostname")."""
        if self._hostname_edited:
            return
        leaf = self.win.selected_leaf()
        seed = getattr(leaf, "default_hostname", "") or core.BRANDING.default_hostname
        if self.hostname.get_text() != seed:
            self._hostname_syncing = True
            try:
                self.hostname.set_text(seed)
            finally:
                self._hostname_syncing = False

    def on_enter(self):
        self.seed_hostname()
        self.user_frame.set_visible(self.win.needs_user_creation())
        show = core.backend() == "daemon"
        self.autologin.set_visible(show)
        self.check.submit(self.partial_recipe())

    def can_continue(self):
        if self.problems.get("hostname") is not None:
            return False
        if self.win.needs_user_creation():
            # A user is required for this image (needs_user_creation), and
            # the password rules are this page's (not empty, typed the same
            # twice); fisherman accepts any.
            return (bool(self.username.get_text()) and bool(self.password.get_text())
                    and self.passwords_match()
                    and self.problems.get("user.username") is None)
        return True


class ConfirmPage(Page):
    title = core.BRANDING.text("confirm_title")

    def __init__(self, win):
        super().__init__(win)
        a11y_name(self, _("Confirm"))
        # confirm_subtitle and confirm_body are the product's own lines
        # (a quote, a tagline); empty in the neutral defaults, so hidden.
        self.subtitle = Gtk.Label(xalign=0, wrap=True)
        self.subtitle.set_visible(False)
        self.append(self.subtitle)
        self.summary = Gtk.Grid(column_spacing=ui.SPACING_SECTION, row_spacing=ui.SPACING_ITEM)
        a11y_name(self.summary, _("Summary"))
        self.append(self.summary)
        # What fisherman would refuse: asked here, before the install starts.
        self.refused = []
        self.refused_generation = 0
        self.refused_label = problem_label()
        self.append(self.refused_label)
        # The install plan (tuna-os/fisherman#371): the disk that fisherman
        # will write to, what it reports about itself, and each device whose
        # data the install destroys, from `fisherman plan --json -`. Hidden
        # until fisherman answers with a valid plan.
        self.plan = None
        self.plan_generation = 0
        self.plan_label = Gtk.Label(xalign=0, wrap=True, selectable=True)
        self.plan_label.set_visible(False)
        self.append(self.plan_label)
        # The install source (#267): download the image (the default), or
        # copy the system that this computer runs from its bootc storage.
        # Shown only when fisherman's probe has an item that qualifies;
        # never on live media.
        self.reuse_source = None
        self.reuse_selected = False
        self.reuse_problems = []
        self.reuse_check = None
        self.reuse_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        self.reuse_box.set_visible(False)
        self.reuse_title = ui.header_label("")
        self.reuse_box.append(self.reuse_title)
        self.reuse_download = Gtk.CheckButton(label=core.BRANDING.text("source_reuse_download"))
        self.reuse_local = Gtk.CheckButton(label=core.BRANDING.text("source_reuse_local"))
        self.reuse_local.set_group(self.reuse_download)
        self.reuse_download.set_active(True)
        self.reuse_detail = Gtk.Label(xalign=0, wrap=True)
        for widget in (self.reuse_download, self.reuse_local, self.reuse_detail):
            self.reuse_box.append(widget)
        self.reuse_problem = problem_label()
        self.reuse_box.append(self.reuse_problem)
        self.reuse_local.connect("toggled", self._on_reuse_toggled)
        self.append(self.reuse_box)
        # The source check (#266) and this computer's bootc storage (#267):
        # what fisherman's probe says about the selected image. Only a
        # blocked source holds Install.
        self.source_label = Gtk.Label(xalign=0, wrap=True, selectable=True)
        # In a scrolled box of its own: this computer's bootc storage can
        # list several images, and the page must not push Back and Install
        # off a small screen.
        self.source_scroll = Gtk.ScrolledWindow()
        self.source_scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        self.source_scroll.set_propagate_natural_height(True)
        self.source_scroll.set_max_content_height(160)
        self.source_scroll.set_child(self.source_label)
        self.source_scroll.set_visible(False)
        self.append(self.source_scroll)
        self.source_generation = 0
        self.source_blocked = False
        self.body = Gtk.Label(xalign=0, wrap=True)
        self.body.set_visible(False)
        self.append(self.body)
        # confirm_warning names the disk that is about to be erased; on_enter
        # fills in the selected one's path, as KDE, COSMIC and Niri do.
        self.warn_label = _warn_row(
            core.BRANDING.text("confirm_warning", disk=_("the selected disk")))
        self.warn_text = self.warn_label.label
        self.append(self.warn_label)
        # First, under the title: it must not be below the fold of a small
        # screen or of large text.
        self.reorder_child_after(self.warn_label, self.get_first_child())
        # Connectivity gate (defaults/conn_check.py): an install that must
        # download its image cannot start offline. GNOME's conn_check page
        # auto-skips on offline installs and otherwise blocks with a
        # Recheck button; this row is that page, folded into confirm so
        # the wizard keeps its eight pages. net_ok starts True and only a
        # real window's async check can turn it False, so test stubs (no
        # check_connectivity) never gate.
        self.net_ok = True
        self.net_row = _warn_row(_("Checking network connection…"))
        self.net_row.set_visible(False)
        self.append(self.net_row)
        netbar = Gtk.Box(spacing=ui.SPACING_ITEM)
        netbar.set_halign(Gtk.Align.END)
        # Help to get online, not only a verdict (#301): the desktop's own
        # network tool, opened on the host.
        self.net_settings = Gtk.Button(label=_("Network settings"))
        self.net_settings.connect("clicked", self._on_network_settings)
        self.net_settings.set_visible(False)
        netbar.append(self.net_settings)
        self.net_recheck = Gtk.Button(label=_("Recheck"))
        self.net_recheck.connect("clicked", lambda *_args: self._check_network())
        self.net_recheck.set_visible(False)
        netbar.append(self.net_recheck)
        self.net_bar = netbar
        self.append(netbar)
        for widget, key in ((self.subtitle, "confirm_subtitle"), (self.body, "confirm_body")):
            line = core.BRANDING.text(key)
            widget.set_text(line)
            widget.set_visible(bool(line))

    # The words of a CatalogMatchError, which holds Install; "" otherwise.
    catalog_refusal = ""

    def on_enter(self):
        self.catalog_refusal = ""
        try:
            recipe = (self.win.wizard_recipe() if hasattr(self.win, "wizard_recipe")
                      else self.win.build_recipe())
        except shared_catalog.CatalogMatchError as exc:
            self._show_catalog_refusal(core.catalog_refusal(exc))
            return
        self._update_reuse(recipe)
        self._fill()

    def _show_catalog_refusal(self, message):
        """Show why this image cannot be installed, and drop the summary, the
        plan and the answers that an earlier visit asked for."""
        self.catalog_refusal = message
        self.plan = None
        self.plan_generation += 1
        self.source_generation += 1
        self.refused_generation += 1
        self._show_summary([])
        self._show_plan([])
        self._show_source([])
        self.reuse_box.set_visible(False)
        self._set_net(True, "")
        self.refused_label.set_text(message)
        self.refused_label.set_visible(True)

    def _fill(self):
        r = self.win.build_recipe()
        disk = r.get("disk") or self.win.pages["destination"].selected_disk()["path"]
        if r.get("sourceReuse"):
            image = core.BRANDING.text("source_reuse_install_from").replace(
                "{value}", self.reuse_source["ref"])
        else:
            image = (r.get("image") or self.win.pages["source"].live_image
                     or _("this live system"))
        # The same rows, in the same order, as KDE's confirm step.
        daemon = core.backend() == "daemon"
        rows = [
            (_("Target disk"), self._disk_text(disk) if daemon else disk)]
        if not daemon:
            # The daemon takes no filesystem: the image decides it.
            rows.append((_("Filesystem"), filesystem_label(r["filesystem"])))
        rows += [
            (_("Encryption"), encryption_text(r["encryption"]["type"] or "none", "_label")),
            (_("Hostname"), r["hostname"]),
            (_("Image"), image),
        ]
        if r.get("targetImgref") and r["targetImgref"] != r.get("image"):
            # The image that updates follow, when it is not the one installed.
            rows.append((_("Updates from"), r["targetImgref"]))
        if r.get("user", {}).get("username"):
            rows.append((_("User"), r["user"]["username"]))
        # What the installed system gets of the identity page's picks (#292).
        keep = _("The image's setting")
        rows += [
            (_("Language"), locale_checks.language_label(r["locale"])
             if r.get("locale") else keep),
            (_("Keyboard"), locale_checks.keyboard_label(r["keyboard"]["layout"])
             if r.get("keyboard") else keep),
            (_("Time zone"), locale_checks.timezone_label(r["timezone"])
             if r.get("timezone") else keep)]
        self._show_summary(rows)
        selected = self.win.pages["destination"].selected_disk()
        warn_key = (
            "confirm_warning_removable"
            if selected and selected.get("removable")
            else "confirm_warning"
        )
        if self._install_mode() == "free_space":
            # COSMIC's line: nothing that is on the disk goes.
            self.warn_text.set_text(
                _("The installer writes to the free space on {disk}. It keeps "
                  "the data that is there.").format(disk=disk))
        else:
            self.warn_text.set_text(core.BRANDING.text(warn_key, disk=disk))
        self._start_plan(r)
        self._check_source(r)
        self._check_network()
        self._check_refused(r)

    def _install_mode(self):
        """The mode that the install will send (WipePage.install_mode)."""
        wipe = (self.win.pages or {}).get("wipe")
        return wipe.install_mode() if wipe is not None else "erase"

    def _disk_text(self, path):
        select = getattr(self.win.pages["destination"], "selected_disk", None)
        row = select() if callable(select) else None
        if not row or row.get("path") != path or row.get("title") in ("", path, None):
            return path
        return f"{row['title']} ({', '.join(b for b in (path, row.get('size_label')) if b)})"

    def _show_summary(self, rows):
        child = self.summary.get_first_child()
        while child is not None:
            following = child.get_next_sibling()
            self.summary.remove(child)
            child = following
        for i, (name, value) in enumerate(rows):
            key = Gtk.Label(label=name + ":", xalign=0, yalign=0)
            key.add_css_class(ui.DIM)
            text = Gtk.Label(label=value, xalign=0, hexpand=True, selectable=False,
                             wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR)
            self.summary.attach(key, 0, i, 1, 1)
            self.summary.attach(text, 1, i, 1, 1)

    def summary_text(self):
        """The summary rows as text, one "name: value" a line."""
        cell = self.summary.get_child_at
        lines, i = [], 0
        while cell(0, i) is not None:
            lines.append(f"{cell(0, i).get_text()} {cell(1, i).get_text()}")
            i += 1
        return "\n".join(lines)

    # How the daemon is asked; tests replace both.
    refused_request = staticmethod(
        lambda recipe, mode: core.recipe_problems(recipe, install_mode=mode))
    refused_start = staticmethod(lambda fn: threading.Thread(target=fn, daemon=True).start())

    def _check_refused(self, recipe):
        """Validate the whole recipe on the daemon before Install can be
        pressed. The daemon refused an unencrypted install only after the
        install had started (tuna-os/tunaOS run 45639909696)."""
        self.refused_generation += 1
        generation = self.refused_generation
        self._on_refused(generation, [])
        if core.backend() != "daemon" or core.dry_run():
            return
        request = self.refused_request
        mode = self._install_mode()

        def work():
            GLib.idle_add(self._on_refused, generation, request(recipe, mode))

        self.refused_start(work)

    def _on_refused(self, generation, problems):
        if generation != self.refused_generation:
            return False
        self.refused = list(problems or [])
        self.refused_label.set_text("\n".join(self.refused))
        self.refused_label.set_visible(bool(self.refused))
        refresh = getattr(self.win, "refresh_nav", None)
        if refresh is not None:
            refresh()
        return False

    # How a plan is asked and where it runs; tests replace both.
    plan_request = staticmethod(lambda recipe: core.request_plan(recipe))
    plan_start = staticmethod(lambda fn: threading.Thread(target=fn, daemon=True).start())

    def _start_plan(self, recipe):
        """Ask `fisherman plan --json -` about the recipe that Next would
        install, off the UI thread, and forget the plan of an earlier
        visit. The recipe goes to fisherman on stdin; the worker drops it
        with its answer. A dry run (the capture) has no fisherman to ask."""
        self.plan_generation += 1
        self.plan = None
        self._show_plan([])
        if core.dry_run():
            return
        generation = self.plan_generation
        request = self.plan_request

        def work():
            answer = request(recipe)
            GLib.idle_add(self._on_plan, generation, answer)

        self.plan_start(work)

    def _on_plan(self, generation, answer):
        """Show a valid plan of this visit. No plan (an older fisherman, a
        timeout, an invalid recipe) leaves the page as it was: the field
        checks name a problem, and the install runs its own checks."""
        if generation != self.plan_generation:
            return False
        result, error = answer
        if error is not None or not result or not result.get("valid"):
            return False
        self.plan = result["plan"]
        self._show_plan(install_plan.rows(self.plan, core.BRANDING.text))
        return False

    def _show_plan(self, rows):
        lines = [title + ("\n    " + detail if detail else "") for title, detail in rows]
        if lines:
            lines.insert(0, core.BRANDING.text("confirm_plan_title"))
        self.plan_label.set_text("\n".join(lines))
        self.plan_label.set_visible(bool(lines))

    def bind_disk(self, recipe):
        """`recipe` bound to the disk that this page's plan showed: with
        `diskIdentity`, so that fisherman refuses the install if another
        device is now at that path (`disk_identity_mismatch`). `recipe`
        unchanged with no plan, a manual layout, a plan for another disk,
        or a disk that reports nothing to bind to."""
        if self.plan is None:
            return recipe
        return install_plan.bind(recipe, self.plan)

    def apply_source(self, recipe):
        """`recipe` with the install source that this page selected."""
        if not (self.reuse_selected and self.reuse_source):
            return recipe
        return source_check.apply_reuse(recipe, self.reuse_source)

    def _update_reuse(self, recipe):
        """Offer this computer's system as a second install source when the
        probe has an item that qualifies. The download stays selected until
        the user picks the item; a different item, or none, drops the
        choice."""
        update_ref = recipe.get("targetImgref") or recipe.get("image") or ""
        result, _error = core.probe()
        source = source_check.reuse_source(result, update_ref)
        if not source or (self.reuse_source or {}).get("digest") != source["digest"]:
            self.reuse_selected = False
            self.reuse_problems = []
        self.reuse_source = source
        rows = source_check.reuse_rows(source, update_ref, core.BRANDING.text)
        self.reuse_box.set_visible(bool(rows))
        if not rows:
            return
        self.reuse_title.set_property("label", core.BRANDING.text("source_reuse_title"))
        (_k1, download, download_detail), (_k2, local, local_detail) = rows
        self.reuse_download.set_label(download)
        self.reuse_local.set_label(local)
        self.reuse_detail.set_text(local_detail if self.reuse_selected else download_detail)
        if self.reuse_local.get_active() != self.reuse_selected:
            (self.reuse_local if self.reuse_selected else self.reuse_download).set_active(True)
        self._show_reuse_problems()
        if self.reuse_selected:
            self._check_reuse(recipe)

    def _on_reuse_toggled(self, button):
        if button.get_active() == self.reuse_selected or not self.reuse_source:
            return
        self.reuse_selected = button.get_active()
        self.reuse_problems = []
        self.on_enter()
        self.win.refresh_nav()

    def _check_reuse(self, recipe):
        """`fisherman validate --json --partial -` for the reuse fields;
        a problem shows in the words of `validate_<code>` and holds Next."""
        if self.reuse_check is None:
            self.reuse_check = live_check(self._on_reuse_checked)
        self.reuse_check.submit(source_check.reuse_fragment(
            source_check.apply_reuse(recipe, self.reuse_source)))

    def _on_reuse_checked(self, problems, error):
        if not self.reuse_selected:
            return
        self.reuse_problems = [] if error is not None else list(problems or [])
        self._show_reuse_problems()
        refresh = getattr(self.win, "refresh_nav", None)
        if refresh is not None:
            refresh()

    def _show_reuse_problems(self):
        lines = [fisherman_validate.render(p, core.BRANDING.text) for p in self.reuse_problems]
        self.reuse_problem.set_text("\n".join(lines))
        self.reuse_problem.set_visible(bool(lines))

    def _check_source(self, recipe):
        """Probe the selected source off the UI thread, and drop a reply
        for an older visit. The probe gets image references only."""
        self.source_generation += 1
        generation = self.source_generation
        self.source_blocked = False
        if core.backend() == "daemon":
            # The daemon installs the image of the medium: nothing to probe.
            self._show_source([])
            return
        req = source_check.recipe_request(recipe, core.is_live())
        args = source_check.probe_args(req)
        if not args:
            self._show_source([])
            return
        self._show_source(source_check.rows(None, None, core.BRANDING.text))
        if core.dry_run():
            # The capture reads BOOTC_INSTALLER_FAKE_PROBE; answer on this
            # thread so the screenshot shows the result, not "Checking".
            self._on_source(generation, req, core.probe_source(args))
            return

        def work():
            result = core.probe_source(args)
            GLib.idle_add(self._on_source, generation, req, result)

        threading.Thread(target=work, daemon=True).start()

    def _on_source(self, generation, req, result):
        if generation != self.source_generation:
            return False
        view = source_check.source_check(result, req)
        if view["state"] == "stale":
            return False
        self.source_blocked = source_check.blocks_install(view)
        self._show_source(source_check.rows(
            view, source_check.bootc_store(result), core.BRANDING.text,
            reuse=bool(self.reuse_selected and self.reuse_source)))
        refresh = getattr(self.win, "refresh_nav", None)
        if refresh is not None:
            refresh()
        return False

    def _show_source(self, rows):
        lines = [title + ("\n    " + subtitle if subtitle else "") for title, subtitle in rows]
        self.source_label.set_text("\n".join(lines))
        self.source_label.set_visible(bool(lines))
        self.source_scroll.set_visible(bool(lines))

    def _check_network(self):
        """Ask the window whether this install needs the network, and if so
        probe it off the UI thread (locale.has_connectivity). The window
        owns the answer because only it sees all pages: live media installs
        the running system, and an image already in the host's stores needs
        no download (offline_images). Test doubles have no
        check_connectivity and keep net_ok True."""
        check = getattr(self.win, "check_connectivity", None)
        if check is None:
            return
        if core.dry_run():
            # The screenshot harness drives on_enter with no route out;
            # probing would stall the capture and paint a "Checking…"
            # row into the committed screenshot.
            self._set_net(True, "")
            return
        needs, offline = self.win.describe_connectivity()
        if not needs:
            self._set_net(True, "")
            return
        self._set_net(True, _("Checking network connection…"))
        self.win.refresh_nav()
        # The registry of the image this install downloads is probed first.
        image = self.win.source_and_target()[0]

        def probe():
            ok = locale_checks.has_connectivity(imgref=image)
            GLib.idle_add(self._on_net_result, ok, offline)

        threading.Thread(target=probe, daemon=True).start()

    NO_NETWORK = _("No network connection. The selected image must be "
                   "downloaded. Open Network settings to connect, then press "
                   "Recheck; or go back and choose an image marked "
                   "[available offline].")
    NO_NETWORK_TOOL = _("No network settings tool was found on this system. "
                        "Connect with the network icon of the panel, then "
                        "press Recheck.")

    def _on_net_result(self, ok, offline):
        if ok:
            self._set_net(True, "")
        else:
            self._set_net(False, self.NO_NETWORK)
        self.win.refresh_nav()
        return False

    def _on_network_settings(self, *_args):
        if not core.open_network_settings():
            self._set_net(False, self.NO_NETWORK + "\n\n" + self.NO_NETWORK_TOOL)

    def _set_net(self, ok, message):
        self.net_ok = ok
        if message:
            self.net_row.label.set_text(message)
        self.net_row.set_visible(bool(message))
        self.net_recheck.set_visible(not ok)
        self.net_settings.set_visible(not ok)

    def can_continue(self):
        return (self.net_ok and not self.catalog_refusal and not self.source_blocked
                and not self.refused
                and not (self.reuse_selected and self.reuse_problems))

    def forced_erase(self):
        """Whether Next must pass the countdown dialog: on the daemon
        backend, a forced fit (insufficient free space, a foreign disk
        label), or a disk with data that offered no wipe-or-free choice. The
        recipe backend never knows the fit, so Next installs as before."""
        if core.backend() != "daemon":
            return False
        destination = (self.win.pages or {}).get("destination")
        select = getattr(destination, "selected_disk", None)
        selected = select() if callable(select) else None
        return ((selected or {}).get("fit") in core.FORCED_FITS
                or (core.disk_has_data(selected)
                    and not core.disk_can_share(selected)))

    def confirm_advance(self):
        """Run the forced-erase countdown dialog; False stays on confirm."""
        if not self.forced_erase():
            return True
        destination = (self.win.pages or {}).get("destination")
        select = getattr(destination, "selected_disk", None)
        selected = select() if callable(select) else None
        dialog = gates.CountdownEraseDialog(
            self.get_root(), (selected or {}).get("path", ""))
        response = gates.run_dialog(dialog)
        dialog.destroy()
        return response == Gtk.ResponseType.OK
