"""A daemon call that fails before Install ends on the failed result page.

A polkit denial of ConfigureTarget is a Varlink error reply, no DaemonError:
the install thread died and the progress page stayed at 0%.
"""

import types

import gi
import pytest
from bootc_shared import validate as fisherman_validate

gi.require_version("Gtk", "4.0")
from tuna_installer_pantheon import app, core, pages_run  # noqa: E402
from tuna_installer_pantheon import daemon as daemon_client  # noqa: E402

varlink = daemon_client._load_client()
ERRORS = [
    varlink.VarlinkError("io.tunaos.Fisherman.PermissionDenied"),
    varlink.ProtocolError("the service closed the connection"),
    OSError("broken pipe"),
]


class _Window:
    _new_install_log = app.InstallerWindow._new_install_log
    _finish_daemon_install = app.InstallerWindow._finish_daemon_install
    _cancel_requested = False
    _install_log = None

    def __init__(self):
        self.results = []

    def daemon_config(self, _recipe):
        return {}

    def _show_result(self, ok, cancelled=False, message=None):
        self.results.append((ok, cancelled, message))


class _Now:
    """threading.Thread, but the work is done when start() returns."""

    def __init__(self, target, daemon=None):
        self.start = target


def _run(tmp_path, monkeypatch, error, cancel=False):
    window, installs = _Window(), []

    def configure_target(**_target):
        window._cancel_requested = cancel
        raise error

    fake = types.SimpleNamespace(configure_target=configure_target,
                                 install=installs.append)
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    monkeypatch.setattr(core, "get_daemon", lambda: fake)
    monkeypatch.setattr(app.GLib, "idle_add", lambda fn, *args: fn(*args))
    monkeypatch.setattr(app.threading, "Thread", _Now)
    app.InstallerWindow._start_daemon_install(window, None,
                                              {"hostname": "tuna"})
    assert installs == []
    assert window._daemon_running is False
    return window.results


@pytest.mark.parametrize("error", ERRORS, ids=lambda e: type(e).__name__)
def test_a_failed_call_shows_the_failed_result(tmp_path, monkeypatch, error):
    assert _run(tmp_path, monkeypatch, error) == [(False, False, str(error))]


def test_a_confirmed_cancel_still_shows_cancelled(tmp_path, monkeypatch):
    assert _run(tmp_path, monkeypatch, ERRORS[0], cancel=True) == [
        (False, True, None)]


def _denying(monkeypatch, error, *denied):
    """A daemon on the daemon backend that raises `error` for `denied` calls."""
    answers = {"probe": {}, "requirements": {}, "validate": {},
               "configure_target": {}, "list_candidates": []}

    def method(name):
        def call(*_args, **_kwargs):
            if name in denied:
                raise error
            return answers[name]
        return call

    fake = types.SimpleNamespace(**{name: method(name) for name in answers})
    monkeypatch.setattr(core, "backend", lambda: "daemon")
    monkeypatch.setattr(core, "get_daemon", lambda: fake)


RECIPE = {"disk": "/dev/vda", "hostname": "tuna"}


@pytest.mark.parametrize("denied", ["validate", "configure_target"])
@pytest.mark.parametrize("error", ERRORS, ids=lambda e: type(e).__name__)
def test_autoinstall_goes_on_to_the_install(monkeypatch, error, denied):
    """The install makes the call again and shows why it failed."""
    _denying(monkeypatch, error, denied)
    entered = []
    window = types.SimpleNamespace(
        _load_autoinstall_recipe=lambda _path: dict(RECIPE),
        _show_result=None, _enter=entered.append)
    app.InstallerWindow._start_autoinstall(window, "recipe.json")
    assert entered == [app.PAGE_ORDER.index("progress")]
    assert window._autoinstall_pending == RECIPE


@pytest.mark.parametrize("denied", ["validate", "configure_target"])
@pytest.mark.parametrize("error", ERRORS, ids=lambda e: type(e).__name__)
def test_a_live_check_answers_could_not_run(monkeypatch, error, denied):
    _denying(monkeypatch, error, denied)
    with pytest.raises(fisherman_validate.ValidateError, match=str(error)):
        core.daemon_fragment_errors({"hostname": "tuna"})


@pytest.mark.parametrize("error", ERRORS, ids=lambda e: type(e).__name__)
def test_a_denied_probe_is_an_answer(monkeypatch, error):
    _denying(monkeypatch, error, "probe")
    assert core._daemon_probe() == (None, str(error))
    assert core.rst_detected() is False
    assert core.daemon_disk_view() == ([], str(error))


@pytest.mark.parametrize("error", ERRORS, ids=lambda e: type(e).__name__)
def test_denied_disk_details_are_an_answer(monkeypatch, error):
    _denying(monkeypatch, error, "requirements", "list_candidates")
    assert core._daemon_probe()[1] is None
    assert core.daemon_disk_view() == ([], str(error))


@pytest.mark.parametrize("error", ERRORS, ids=lambda e: type(e).__name__)
def test_a_denied_probe_leaves_the_finish_page_on_reboot(monkeypatch, error):
    _denying(monkeypatch, error, "probe")
    assert pages_run.HandoffPage.handoff_mode(None) == ("reboot", "")


def test_no_candidate_devices_is_no_error(monkeypatch):
    _denying(monkeypatch, varlink.VarlinkError(
        "io.systemd.SysInstall.NoCandidateDevices"), "list_candidates")
    assert core.daemon_disk_view() == ([], None)
