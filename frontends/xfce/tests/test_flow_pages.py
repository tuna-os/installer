# test_flow_pages.py - wipe-or-free, daemon disk list, forced erase, done states
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The install-path screens: the disk list from SysInstall fit, the choice
# between free space and the whole disk, the forced-erase countdown, and
# the done page's Try again / Not now / reboot-failed states.

import types

import pytest

from tuna_installer_xfce import app, core, pages


@pytest.fixture
def win():
    return types.SimpleNamespace(
        region=pages.RegionState(), install_mode="erase",
        refresh_nav=lambda: None)


def _disk(**over):
    row = {"path": "/dev/nvme0n1", "title": "Mock NVMe",
           "size_label": "476.9 GiB", "transport_label": "NVMe",
           "removable": False, "eligible": True,
           "fit": "enough_free_space", "minimal_size_bytes": 1,
           "free_bytes": 512110190592,
           "existing_data": {"operatingSystems": ["Windows"],
                             "partitions": [{"path": "/dev/nvme0n1p1"}],
                             "hasPartitionTable": True, "hasLuks": False}}
    row.update(over)
    return row


class _Daemon:
    def __init__(self, rows=(), error=None):
        self._rows = rows
        self._error = error

    def probe(self):
        return {"disks": [
            {"path": r["path"], "sizeBytes": 1, "sizeLabel": r["size_label"],
             "model": "", "vendor": "", "transport": "",
             "removable": False, "eligible": r["eligible"],
             "excludedReason": r.get("excluded_reason"),
             "freeBytes": r["free_bytes"],
             "minimalSizeBytes": r["minimal_size_bytes"],
             "intelRst": False, "existingData": r["existing_data"]}
            for r in self._rows]}

    def list_candidates(self):
        if self._error is not None:
            from tuna_installer_xfce import daemon as daemon_client
            raise daemon_client.DaemonError(self._error)
        yield from ({"node": r["path"], "fit": r["fit"]} for r in self._rows)

    def validate(self, config, partial=True):
        """checkFit in fishermand's varlinkapi/service.go."""
        (row,) = [r for r in self._rows if r["path"] == config["disk"]]
        mode = config.get("installMode")
        code = None
        if row["fit"] == "disk_too_small":
            code = "disk_too_small"
        elif (mode is None and not partial
              and row["existing_data"].get("hasPartitionTable")):
            code = "install_mode_required"
        elif mode == "free_space" and row["fit"] in core.FORCED_FITS:
            code = row["fit"]
        errors = [{"field": "disk", "code": code, "message": code}] if code else []
        return {"valid": not errors, "errors": errors}

    def configure_target(self, **_choices):
        return {"errors": []}


@pytest.fixture
def daemon_backend(monkeypatch):
    monkeypatch.setattr(core, "backend", lambda: "daemon")
    yield
    core.reset_daemon()


class TestDaemonDiskView:
    def test_eligible_disk_selectable(self, monkeypatch, daemon_backend):
        monkeypatch.setattr(core, "get_daemon", lambda: _Daemon([_disk()]))
        rows, error = core.daemon_disk_view()
        assert error is None
        assert len(rows) == 1
        assert rows[0]["eligible"] is True
        assert rows[0]["fit"] == "enough_free_space"

    def test_too_small_disk_listed_unusable(self, monkeypatch, daemon_backend):
        small = _disk(path="/dev/sdb", eligible=False, fit="disk_too_small",
                      free_bytes=8589934592, minimal_size_bytes=21474836480,
                      existing_data={})
        monkeypatch.setattr(core, "get_daemon", lambda: _Daemon([small]))
        (row,), error = core.daemon_disk_view()
        assert error is None
        assert row["eligible"] is False
        assert row["minimal_size_bytes"] == 21474836480

    def test_probe_failure_is_an_error(self, monkeypatch, daemon_backend):
        from tuna_installer_xfce import daemon as daemon_client

        def fail():
            raise daemon_client.DaemonError("gone")

        monkeypatch.setattr(core, "get_daemon", fail)
        rows, error = core.daemon_disk_view()
        assert rows == [] and error == "gone"


class TestDestinationDaemon:
    def test_unusable_disks_sit_in_a_second_list(self, monkeypatch,
                                                 daemon_backend, win):
        small = _disk(path="/dev/sdb", eligible=False, fit="disk_too_small",
                      free_bytes=8589934592, minimal_size_bytes=21474836480,
                      existing_data={})
        monkeypatch.setattr(core, "get_daemon",
                            lambda: _Daemon([_disk(), small]))
        page = pages.DestinationPage(win)
        page.show_all()
        page.on_enter()
        assert page.selected_disk()["path"] == "/dev/nvme0n1"
        assert page.can_continue()

    def test_empty_state_offers_rescan_and_power_off(self, monkeypatch,
                                                     daemon_backend, win):
        monkeypatch.setattr(core, "get_daemon", lambda: _Daemon([]))
        page = pages.DestinationPage(win)
        page.show_all()
        page.on_enter()
        assert not page.can_continue()

    @staticmethod
    def _texts(page):
        """The text of each label on the page."""
        found, todo = [], [page]
        while todo:
            widget = todo.pop()
            if hasattr(widget, "get_text"):
                found.append(widget.get_text())
            if hasattr(widget, "get_children"):
                todo += widget.get_children()
        return found

    def test_a_too_small_disk_says_why(self, monkeypatch, daemon_backend, win):
        disk = _disk(path="/dev/sdb", eligible=False, fit="disk_too_small",
                     free_bytes=8 << 30, minimal_size_bytes=20 << 30)
        monkeypatch.setattr(core, "get_daemon", lambda: _Daemon([disk]))
        page = pages.DestinationPage(win)
        page.on_enter()
        (row,) = [t for t in self._texts(page) if "/dev/sdb" in t and "—" in t]
        assert row.endswith("— needs at least 20 GiB")
        assert not page.radios and not page.can_continue()

    @pytest.mark.parametrize("fit, reason", [
        ("insufficient_free_space", "8 GiB free, and the installation needs 20 GiB"),
        ("conflicting_disk_label_present", "does not allow another system"),
    ])
    def test_a_forced_fit_can_be_picked_and_says_that_it_erases(
            self, monkeypatch, daemon_backend, win, fit, reason):
        disk = _disk(path="/dev/sdb", fit=fit, free_bytes=8 << 30,
                     minimal_size_bytes=20 << 30)
        monkeypatch.setattr(core, "get_daemon", lambda: _Daemon([disk]))
        page = pages.DestinationPage(win)
        page.on_enter()
        assert page.selected_disk()["path"] == "/dev/sdb"
        assert page.can_continue()
        text = page.warn_label.get_text()
        assert "/dev/sdb" in text and reason in text
        assert "will be erased" in text

    @pytest.mark.parametrize("fit", list(core.FORCED_FITS))
    def test_a_forced_fit_beside_another_disk_is_not_preselected(
            self, monkeypatch, daemon_backend, win, fit):
        monkeypatch.setattr(core, "get_daemon", lambda: _Daemon(
            [_disk(fit=fit), _disk(path="/dev/sdb", existing_data={})]))
        page = pages.DestinationPage(win)
        page.on_enter()
        assert [r.disk["path"] for r in page.radios] == ["/dev/nvme0n1", "/dev/sdb"]
        assert page.selected_disk() is None and not page.can_continue()

    @pytest.mark.parametrize("over", [
        {"eligible": False, "excluded_reason": "live_media"},
        {"eligible": False, "excluded_reason": "loop"},
        {"eligible": False, "excluded_reason": "too_small"},
        {"fit": "disk_too_small"},
        {"fit": "a_fit_of_a_newer_daemon"},
    ])
    @pytest.mark.parametrize("fit", list(core.FORCED_FITS))
    def test_no_other_disk_becomes_selectable(self, monkeypatch, daemon_backend,
                                              win, fit, over):
        """The medium, a loop device and a too-small disk stay out, also
        when the daemon reports a forced fit for them."""
        monkeypatch.setattr(core, "get_daemon",
                            lambda: _Daemon([_disk(**{"fit": fit, **over})]))
        page = pages.DestinationPage(win)
        page.on_enter()
        assert not page.radios and not page.can_continue()

    @pytest.mark.parametrize("over, erases", [
        ({}, False), ({"existing_data": {}}, True)])
    def test_the_warning_says_erased_only_without_a_choice(
            self, monkeypatch, daemon_backend, win, over, erases):
        monkeypatch.setattr(core, "get_daemon", lambda: _Daemon([_disk(**over)]))
        page = pages.DestinationPage(win)
        page.on_enter()
        text = page.warn_label.get_text()
        assert "/dev/nvme0n1" in text
        assert ("will be erased" in text) is erases


class TestWipePage:
    def _win(self, disk):
        return types.SimpleNamespace(
            region=pages.RegionState(), install_mode="erase",
            refresh_nav=lambda: None,
            pages={"destination": types.SimpleNamespace(
                selected_disk=lambda: disk)})

    def test_tight_disk_skips(self, daemon_backend):
        page = pages.WipePage(self._win(_disk(free_bytes=0)))
        assert page.should_show() is False

    def test_data_and_free_space_shows(self, daemon_backend):
        page = pages.WipePage(self._win(_disk()))
        assert page.should_show() is True
        assert page.get_accessible().get_name() == "Existing data found"
        page.show_all()
        page.on_enter()
        assert "Windows" in page.detail.get_text()

    def test_empty_disk_skips(self, daemon_backend):
        page = pages.WipePage(self._win(_disk(existing_data={})))
        assert page.should_show() is False


    def test_recipe_backend_skips(self, monkeypatch, win):
        monkeypatch.setattr(core, "backend", lambda: "recipe")
        page = pages.WipePage(win)
        assert page.should_show() is False

    def test_choice_sets_install_mode(self, daemon_backend):
        win = self._win(_disk())
        page = pages.WipePage(win)
        page.show_all()
        page.on_enter()
        page.wipe_radio.set_active(True)
        assert win.install_mode == "erase"
        page.free_radio.set_active(True)
        assert win.install_mode == "free_space"

    def test_building_the_page_leaves_the_mode_alone(self, daemon_backend):
        win = self._win(_disk())
        pages.WipePage(win)
        assert win.install_mode == "erase"

    @staticmethod
    def _sent_mode(win):
        """The installMode that reaches fishermand."""
        config = app.InstallerWindow.daemon_config(win, {"disk": "/dev/vda"})
        return config["installMode"]

    def test_building_the_window_leaves_the_mode_alone(self):
        window = app.InstallerWindow(None)
        try:
            assert window.install_mode == "erase"
            assert self._sent_mode(window) == "erase"
        finally:
            window.destroy()

    def test_skipped_page_erases_an_empty_disk(self, daemon_backend):
        win = self._win(_disk(existing_data={}))
        win.pages["wipe"] = page = pages.WipePage(win)
        assert page.should_show() is False
        assert self._sent_mode(win) == "erase"

    def test_shown_page_starts_on_free_space(self, daemon_backend):
        win = self._win(_disk())
        win.pages["wipe"] = page = pages.WipePage(win)
        page.on_enter()
        assert page.free_radio.get_active()
        assert not page.wipe_radio.get_active()
        assert self._sent_mode(win) == "free_space"

    def test_same_disk_keeps_the_choice(self, daemon_backend):
        win = self._win(_disk())
        win.pages["wipe"] = page = pages.WipePage(win)
        page.on_enter()
        page.wipe_radio.set_active(True)
        page.on_enter()
        assert page.wipe_radio.get_active()
        assert self._sent_mode(win) == "erase"

    def test_another_disk_starts_on_free_space_again(self, daemon_backend):
        win = self._win(_disk())
        win.pages["wipe"] = page = pages.WipePage(win)
        page.on_enter()
        page.wipe_radio.set_active(True)
        win.pages["destination"].selected_disk = lambda: _disk(path="/dev/sdb")
        page.on_enter()
        assert page.free_radio.get_active()
        assert self._sent_mode(win) == "free_space"

    def test_free_space_choice_does_not_follow_to_an_empty_disk(
            self, daemon_backend):
        win = self._win(_disk())
        win.pages["wipe"] = page = pages.WipePage(win)
        page.on_enter()
        assert self._sent_mode(win) == "free_space"
        win.pages["destination"].selected_disk = lambda: _disk(
            path="/dev/sdb", existing_data={})
        assert self._sent_mode(win) == "erase"

    @pytest.mark.parametrize("fit", list(core.FORCED_FITS))
    def test_forced_fit_offers_no_free_space(self, daemon_backend, fit):
        page = pages.WipePage(self._win(_disk(fit=fit)))
        assert page.should_show() is False


class TestForcedErase:
    def _confirm(self, fit, **over):
        win = types.SimpleNamespace(
            region=pages.RegionState(), refresh_nav=lambda: None,
            pages={"destination": types.SimpleNamespace(
                selected_disk=lambda: _disk(fit=fit, **over))})
        return pages.ConfirmPage(win)

    def test_plain_disk_needs_no_dialog(self, monkeypatch):
        monkeypatch.setattr(core, "backend", lambda: "daemon")
        assert self._confirm("enough_free_space").forced_erase() is False

    @pytest.mark.parametrize("fit", list(core.FORCED_FITS))
    def test_forced_fit_needs_the_countdown(self, monkeypatch, fit):
        monkeypatch.setattr(core, "backend", lambda: "daemon")
        assert self._confirm(fit).forced_erase() is True

    @pytest.mark.parametrize("facts", [
        {"free_bytes": 0}, {"minimal_size_bytes": 0}])
    def test_data_without_a_choice_needs_the_countdown(self, monkeypatch, facts):
        """The page that offers free space is skipped, so the install
        erases: that never happens on the plain Next alone."""
        monkeypatch.setattr(core, "backend", lambda: "daemon")
        assert self._confirm("enough_free_space", **facts).forced_erase() is True

    def test_empty_disk_needs_no_countdown(self, monkeypatch):
        monkeypatch.setattr(core, "backend", lambda: "daemon")
        page = self._confirm("enough_free_space", existing_data={})
        assert page.forced_erase() is False

    def test_recipe_never_forces(self, monkeypatch):
        monkeypatch.setattr(core, "backend", lambda: "recipe")
        assert self._confirm("insufficient_free_space").forced_erase() is False

    def test_cancel_stays_on_confirm(self, monkeypatch):
        import gi
        gi.require_version("Gtk", "3.0")
        from gi.repository import Gtk

        monkeypatch.setattr(core, "backend", lambda: "daemon")
        page = self._confirm("insufficient_free_space")
        monkeypatch.setattr(
            pages.gates, "CountdownEraseDialog",
            lambda *a, **k: types.SimpleNamespace(
                run=lambda: Gtk.ResponseType.CANCEL, destroy=lambda: None))
        assert page.confirm_advance() is False

    def test_countdown_dialog_starts_locked(self):
        import gi
        gi.require_version("Gtk", "3.0")

        dialog = pages.gates.CountdownEraseDialog(None, "/dev/vda")
        assert not dialog.erase_btn.get_sensitive()
        assert "3" in dialog.erase_btn.get_label()
        dialog.destroy()


class TestForcedEraseWalk:
    """The real window, from the disk page to the countdown and the install."""

    @pytest.fixture
    def window(self, monkeypatch, daemon_backend):
        window = app.InstallerWindow(None)
        confirm = window.pages["confirm"]
        monkeypatch.setattr(window, "build_recipe", lambda: {
            "disk": window.pages["destination"].selected_disk()["path"],
            "filesystem": "btrfs", "hostname": "box",
            "image": "registry.example/os:1",
            "encryption": {"type": "tpm2-luks"}})
        monkeypatch.setattr(core, "dry_run", lambda: False)
        monkeypatch.setattr(confirm, "_start_plan", lambda _r: None)
        monkeypatch.setattr(confirm, "_check_source", lambda _r: None)
        monkeypatch.setattr(confirm, "_check_network",
                            lambda: confirm._set_net(True, ""))
        monkeypatch.setattr(confirm, "refused_start", lambda fn: fn())
        monkeypatch.setattr(pages.GLib, "idle_add", lambda fn, *args: fn(*args))
        yield window
        window.destroy()

    @staticmethod
    def _open(window, monkeypatch, disk):
        monkeypatch.setattr(core, "get_daemon", lambda: _Daemon([disk]))
        window._enter(app.PAGE_ORDER.index("destination"))
        assert window.next_btn.get_sensitive()

    @pytest.mark.parametrize("fit", list(core.FORCED_FITS))
    def test_from_the_disk_page_to_the_install(self, monkeypatch, window, fit):
        import gi
        gi.require_version("Gtk", "3.0")
        from gi.repository import Gtk

        self._open(window, monkeypatch, _disk(
            fit=fit, free_bytes=8 << 30, minimal_size_bytes=20 << 30))
        window.go(1)
        # No wipe-or-free page: there is no choice.
        assert app.PAGE_ORDER[window.index] == "setup"

        window._enter(app.PAGE_ORDER.index("confirm"))
        confirm = window.pages["confirm"]
        assert confirm.warn_text.get_text() == core.BRANDING.text(
            "confirm_warning", disk="/dev/nvme0n1")
        assert confirm.refused == []
        assert window.next_btn.get_sensitive()

        dialogs, installs, answers = [], [], [
            Gtk.ResponseType.CANCEL, Gtk.ResponseType.OK]

        def answer(dialog):
            dialogs.append((dialog.erase_btn.get_label(),
                            dialog.erase_btn.get_sensitive()))
            return answers.pop(0)

        monkeypatch.setattr(pages.gates.CountdownEraseDialog, "run", answer)
        monkeypatch.setattr(window, "start_install", lambda _page, **_kw:
                            installs.append(window.daemon_config()))
        window.go(1)
        assert app.PAGE_ORDER[window.index] == "confirm" and installs == []
        window.go(1)
        assert app.PAGE_ORDER[window.index] == "progress"
        # Each time the erase button starts locked, at three seconds.
        assert dialogs == [("Erase everything (3)", False)] * 2
        assert [(c["disk"], c["installMode"]) for c in installs] == [
            ("/dev/nvme0n1", "erase")]

    @pytest.mark.parametrize("wipe", [False, True])
    def test_the_check_on_confirm_knows_the_choice(self, monkeypatch, window,
                                                   wipe):
        """fishermand refuses a disk with a partition table when the check
        names no mode (install_mode_required), which held Install."""
        self._open(window, monkeypatch, _disk())
        window.go(1)
        assert app.PAGE_ORDER[window.index] == "wipe"
        page = window.pages["wipe"]
        (page.wipe_radio if wipe else page.free_radio).set_active(True)
        window._enter(app.PAGE_ORDER.index("confirm"))
        assert window.pages["confirm"].refused == []
        assert window.next_btn.get_sensitive()


class TestDoneStates:
    def _done(self):
        return pages.DonePage(types.SimpleNamespace(trawl=types.SimpleNamespace(
            set_fill=lambda _f: None), _enter=lambda _i: None))

    def test_try_again_goes_back_to_confirm(self):
        seen = []
        win = types.SimpleNamespace(
            _enter=seen.append,
            pages={"confirm": object()})
        page = pages.DonePage(win)
        page.show_all()
        page.set_result(False, "tail")
        assert page.try_btn.get_visible()
        page._on_try_again()
        assert seen == [app.PAGE_ORDER.index("confirm")]

    def test_not_now_only_when_installed(self):
        page = self._done()
        page.show_all()
        page.set_result(True, "")
        assert page.not_now_btn.get_visible()
        assert not page.try_btn.get_visible()
        assert page.not_now_btn.get_label() == "N_ot now"
        assert page.get_accessible().get_name() == "Done"
        page.set_result(False, "tail", cancelled=True)
        assert not page.not_now_btn.get_visible()
        assert page.try_btn.get_visible()
        assert page.try_btn.get_label() == "_Try again"

    def test_reboot_failure_shows_inline(self, monkeypatch):
        monkeypatch.setattr(core, "backend", lambda: "recipe")

        def fail(_argv):
            raise OSError("inhibited")

        monkeypatch.setattr(core, "host_run", fail)
        page = self._done()
        page.show_all()
        page.set_result(True, "")
        page._on_reboot()
        assert page.reboot_error.get_text()
