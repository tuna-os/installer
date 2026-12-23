"""A log that cannot be opened or written does not stop the install (#457,
"Install log" in shared/progress/README.md).

The two failures: the log does not open (a regular file is where its
directory must be; not chmod, because CI can run as root), and the stream
raises on each write, flush and close. In both cases the install goes on,
the page gets each line, and the recovery key stays out of the tail that a
failed install shows.
"""

import json
import types

import gi
import pytest

gi.require_version("Gtk", "4.0")
from tuna_installer_pantheon import app, core  # noqa: E402

KEY = "aaaa-bbbb-cccc-dddd"
KEY_EVENT = json.dumps({"type": "recovery_key", "key": KEY}) + "\n"


@pytest.fixture
def no_log_dir(tmp_path, monkeypatch):
    """XDG_STATE_HOME where the log directory cannot be made."""
    (tmp_path / "tuna-installer").write_text("not a directory")
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    return tmp_path


class _BrokenStream:
    calls = 0

    def _fail(self, *_args):
        self.calls += 1
        raise OSError("disk full")

    write = flush = close = _fail


class _Window:
    """What the two install paths and the line handler read of the window."""

    _new_install_log = app.InstallerWindow._new_install_log
    _on_exit = app.InstallerWindow._on_exit
    _on_output = app.InstallerWindow._on_output
    _read_lines = app.InstallerWindow._read_lines
    _daemon_line = app.InstallerWindow._daemon_line
    _finish_daemon_install = app.InstallerWindow._finish_daemon_install
    _install_running = lambda self: False  # noqa: E731
    _dry_run_source = None
    _autoinstall_pending = None
    _cancel_requested = False
    _closing = False
    _install_log = None

    def __init__(self):
        self.results = []

    def daemon_config(self, _recipe):
        return {}

    def _show_result(self, ok, cancelled=False, message=None):
        self.results.append(ok)


class _Page:
    def __init__(self):
        self.seen = []

    def append_log(self, text):
        self.seen.append(text)


class _Now:
    """threading.Thread, but the work is done when start() returns."""

    def __init__(self, target, daemon=None):
        self.start = target


@pytest.fixture
def recipe_backend(monkeypatch):
    """The recipe path, with the commands that would run recorded."""
    spawned = []

    def spawn(argv, _stdin):
        spawned.append(argv)
        return 4321, 0, 0

    monkeypatch.setattr(core, "dry_run", lambda: False)
    monkeypatch.setattr(core, "backend", lambda: "legacy")
    monkeypatch.setattr(core, "fisherman_argv", lambda: ["fisherman", "-"])
    monkeypatch.setattr(core, "recipe_stdin", lambda recipe: b"{}")
    monkeypatch.setattr(app, "spawn_fisherman", spawn)
    monkeypatch.setattr(app, "GLib", types.SimpleNamespace(
        IOChannel=types.SimpleNamespace(unix_new=lambda fd: types.SimpleNamespace(
            set_flags=lambda flags: None,
            read_line=lambda: (None, "", 0, 0))),
        IOFlags=types.SimpleNamespace(NONBLOCK=0),
        IOStatus=types.SimpleNamespace(NORMAL=0),
        Error=RuntimeError, IO_IN=1, IO_HUP=16,
        io_add_watch=lambda *args: 0, child_watch_add=lambda *args: 0,
        spawn_close_pid=lambda pid: None))
    return spawned


@pytest.fixture
def daemon_backend(monkeypatch):
    """The fishermand path, with a daemon that completes an install."""
    installs = []

    def install(config):
        installs.append(config)
        return iter([{"event": "step_started", "stepId": "partition",
                      "stepIndex": 1, "totalSteps": 10, "overallPct": 4},
                     {"event": "complete", "overallPct": 100}])

    monkeypatch.setattr(core, "get_daemon", lambda: types.SimpleNamespace(
        configure_target=lambda **target: None, install=install))
    monkeypatch.setattr(app.GLib, "idle_add", lambda fn, *args: fn(*args))
    monkeypatch.setattr(app.threading, "Thread", _Now)
    return installs


def _warnings(capsys):
    return capsys.readouterr().err.count("install log")


def test_the_path_is_known_when_the_directory_cannot_be_made(no_log_dir):
    assert core.install_log_path() == str(
        no_log_dir / "tuna-installer" / "install.log")


def test_the_recipe_install_starts_without_a_log(no_log_dir, recipe_backend, capsys):
    window, page = _Window(), _Page()
    app.InstallerWindow.start_install(window, page, recipe={})
    assert recipe_backend == [["fisherman", "-"]]
    app.InstallerWindow._log_line(window, KEY_EVENT, page)
    assert page.seen == [KEY_EVENT]
    assert KEY not in "".join(window._log_tail)
    window._on_exit(4321, 0)
    assert window.results == [True]
    assert _warnings(capsys) == 1


def test_the_daemon_install_runs_without_a_log(no_log_dir, daemon_backend, capsys):
    window, page = _Window(), _Page()
    app.InstallerWindow._start_daemon_install(window, page, {})
    assert daemon_backend == [{}]
    assert len(page.seen) == 2
    assert window.results == [True]
    assert _warnings(capsys) == 1


def test_the_recipe_install_goes_on_when_each_write_fails(
        monkeypatch, recipe_backend, capsys):
    monkeypatch.setattr(core, "open_install_log",
                        lambda: core.InstallLog(_BrokenStream()))
    window, page = _Window(), _Page()
    app.InstallerWindow.start_install(window, page, recipe={})
    lines = [KEY_EVENT, f"[stderr] enrolled slot 1 with {KEY}.\n"]
    for line in lines:
        app.InstallerWindow._log_line(window, line, page)
    assert page.seen == lines
    assert len(window._log_tail) == 2
    assert KEY not in "".join(window._log_tail)
    window._on_exit(4321, 0)
    assert window.results == [True]
    assert _warnings(capsys) == 1


def test_the_daemon_install_goes_on_when_each_write_fails(
        monkeypatch, daemon_backend, capsys):
    monkeypatch.setattr(core, "open_install_log",
                        lambda: core.InstallLog(_BrokenStream()))
    window, page = _Window(), _Page()
    app.InstallerWindow._start_daemon_install(window, page, {})
    assert len(page.seen) == 2
    assert window.results == [True]
    assert _warnings(capsys) == 1


@pytest.mark.parametrize("method", ["write", "flush", "close"])
def test_the_log_stops_at_the_first_failure_of_each_kind(method, capsys):
    """A full disk shows up in write, flush or close: buffering decides."""
    written = []
    stream = types.SimpleNamespace(write=written.append, flush=lambda: None,
                                   close=lambda: None)
    broken = _BrokenStream()
    setattr(stream, method, getattr(broken, method))
    log = core.InstallLog(stream)
    assert log.write("one\n") == "one\n"
    log.flush()
    log.close()
    assert log.write(KEY_EVENT).count(KEY) == 0
    assert broken.calls == 1
    assert _warnings(capsys) == 1


@pytest.mark.parametrize("path", ["recipe", "daemon"])
def test_the_header_is_on_disk_before_the_first_line(
        path, tmp_path, monkeypatch, request):
    """A crash before fisherman's first line must leave the header."""
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    window = _Window()
    if path == "recipe":
        request.getfixturevalue("recipe_backend")
        app.InstallerWindow.start_install(window, _Page(), recipe={})
    else:
        monkeypatch.setattr(app.threading, "Thread", lambda target, daemon=None:
                            types.SimpleNamespace(start=lambda: None))
        app.InstallerWindow._start_daemon_install(window, _Page(), {})
    with open(core.install_log_path(), encoding="utf-8") as log:
        assert log.read().startswith("=== install started")
