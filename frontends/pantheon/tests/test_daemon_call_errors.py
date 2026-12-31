"""A daemon call that fails before Install ends on the failed result page.

A polkit denial of ConfigureTarget is a Varlink error reply, no DaemonError:
the install thread died and the progress page stayed at 0%.
"""

import types

import gi
import pytest

gi.require_version("Gtk", "4.0")
from tuna_installer_pantheon import app, core  # noqa: E402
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
