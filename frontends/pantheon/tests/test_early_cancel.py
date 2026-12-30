"""A cancel that comes before the daemon has the Install request.

The daemon forgets it (`wasInstalling: false`), so the install thread must
not send Install, or must cancel again at the first event.
"""

import types

import gi
import pytest

gi.require_version("Gtk", "4.0")
from tuna_installer_pantheon import app, core  # noqa: E402


class _Daemon:
    """fishermand: Cancel stops only an install that has begun."""

    def __init__(self):
        self.window = None
        self.cancel_at = None
        self.installing = False
        self.installs = 0
        self.cancels = []

    def _person_cancels(self, moment):
        if self.cancel_at == moment:
            app.InstallerWindow.cancel_install(self.window)

    def configure_target(self, **_target):
        self._person_cancels("configure")

    def install(self, _config):
        # The request is on its way, and the daemon does not have it yet.
        self._person_cancels("send")
        self.installs += 1
        self.installing = True
        yield {"event": "step_started", "stepId": "validate_device",
               "stepIndex": 1, "totalSteps": 10, "overallPct": 0}
        if not self.installing:
            yield {"event": "cancelled", "overallPct": 0}
            return
        yield {"event": "step_started", "stepId": "partition",
               "stepIndex": 2, "totalSteps": 10, "overallPct": 4}
        yield {"event": "complete", "overallPct": 100}

    def cancel(self):
        self.cancels.append(self.installing)
        self.installing = False


class _Window:
    _new_install_log = app.InstallerWindow._new_install_log
    _daemon_line = app.InstallerWindow._daemon_line
    _finish_daemon_install = app.InstallerWindow._finish_daemon_install
    terminate_install = app.InstallerWindow.terminate_install
    _install_pid = None
    _dry_run_source = None
    _cancel_requested = False
    _install_log = None

    def __init__(self):
        self.results = []
        self.pages = {"progress": types.SimpleNamespace(
            cancel_btn=types.SimpleNamespace(set_sensitive=lambda on: None))}

    def daemon_config(self, _recipe):
        return {}

    def _show_result(self, ok, cancelled=False, message=None):
        self.results.append("cancelled" if cancelled else ok)


class _Now:
    """threading.Thread, but the work is done when start() returns."""

    def __init__(self, target, daemon=None):
        self.start = target


@pytest.fixture
def daemon(tmp_path, monkeypatch):
    fake = _Daemon()
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    monkeypatch.setattr(core, "get_daemon", lambda: fake)
    monkeypatch.setattr(app.GLib, "idle_add", lambda fn, *args: fn(*args))
    monkeypatch.setattr(app.threading, "Thread", _Now)
    return fake


def _run(daemon, cancel_at):
    daemon.window, daemon.cancel_at = _Window(), cancel_at
    page = types.SimpleNamespace(append_log=lambda text: None)
    app.InstallerWindow._start_daemon_install(
        daemon.window, page, {"hostname": "tuna"})
    return daemon.window.results


def test_a_cancel_before_the_request_never_sends_it(daemon):
    assert _run(daemon, "configure") == ["cancelled"]
    assert daemon.installs == 0


def test_a_cancel_that_overtakes_the_request_is_sent_again(daemon):
    assert _run(daemon, "send") == ["cancelled"]
    assert daemon.cancels == [False, True]


def test_an_exit_before_the_request_never_sends_it(daemon):
    """The window's close calls terminate_install, not cancel_install."""
    daemon.window = window = _Window()
    daemon.configure_target = lambda **_target: window.terminate_install()
    app.InstallerWindow._start_daemon_install(
        window, types.SimpleNamespace(append_log=lambda text: None),
        {"hostname": "tuna"})
    assert daemon.installs == 0


def test_without_a_cancel_the_install_completes(daemon):
    assert _run(daemon, None) == [True]
    assert daemon.cancels == []
