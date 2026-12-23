"""Pantheon refuses a backend operation that it does not declare (#684).

`backends` in frontend.json says what this frontend asks of each backend.
These tests hold the code to that declaration, and show that a refused
operation gives its reason: the daemon backend never falls back to the
fisherman CLI. A pass here is not evidence of a native install.
"""

import json
import os
import pathlib
import re
import socket
import sys
import tempfile
import threading

import gi
import pytest

gi.require_version("Gtk", "4.0")
from bootc_shared import backend as shared_backend  # noqa: E402

from tuna_installer_pantheon import app, core, daemon  # noqa: E402

# conftest replaces core.request_plan for every test; this is the real one.
_REAL_REQUEST_PLAN = core.request_plan

FRONTEND = pathlib.Path(__file__).resolve().parents[1]
REPO = FRONTEND.parents[1]
sys.path.insert(0, str(REPO / "shared" / "ci"))
from frontend_contracts import OPERATIONS  # noqa: E402

DECLARED = json.loads((FRONTEND / "frontend.json").read_text(encoding="utf-8"))["backends"]
REASON = "cannot reach fisherman"


@pytest.fixture
def daemon_only(monkeypatch, tmp_path):
    """The daemon backend, asked for by name, with no socket to answer. Each
    way to the fisherman CLI fails the test."""
    for name in (shared_backend.BACKEND_ENV_ALIAS, shared_backend.DAEMON_FLAG_ENV,
                 shared_backend.CAPTURE_ENV, *shared_backend.SOCKET_ENVS,
                 *shared_backend.SOCKET_DIR_ENVS):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.delenv("TUNA_INSTALLER_DRY_RUN", raising=False)
    monkeypatch.setenv("TUNA_INSTALLER_BACKEND", "daemon")
    monkeypatch.setenv("FISHERMAND_SOCKET_DIR", str(tmp_path / "sockets"))
    (tmp_path / "sockets").mkdir()
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path / "state"))

    def cli(*_args, **_kwargs):
        pytest.fail("the daemon backend used the fisherman CLI")

    monkeypatch.setattr(core, "fisherman_command", cli)
    monkeypatch.setattr(core, "fisherman_argv", cli)
    monkeypatch.setattr(app, "spawn_fisherman", cli)
    core.set_backend(None)
    yield
    core.set_backend(None)


# ─── the declaration and the code agree ──────────────────────────────────

@pytest.mark.parametrize("operation", OPERATIONS["legacy"])
def test_an_undeclared_cli_operation_is_refused(operation):
    def argv():
        return core.fisherman_command(operation, in_flatpak=False, live=False)
    if operation in DECLARED["legacy"]:
        assert argv()
    else:
        with pytest.raises(ValueError, match=f"unknown fisherman purpose '{operation}'"):
            argv()


def test_one_cli_operation_at_least_is_undeclared():
    """Else the test above refuses nothing."""
    assert set(OPERATIONS["legacy"]) - set(DECLARED["legacy"])


def _answer(listener, methods):
    """A scripted peer: records the method of each call, answers with {}."""
    while True:
        try:
            peer, _address = listener.accept()
        except OSError:
            return
        with peer:
            data = b""
            while not data.endswith(b"\0"):
                chunk = peer.recv(65536)
                if not chunk:
                    break
                data += chunk
            else:
                methods.append(json.loads(data[:-1])["method"])
                peer.sendall(b'{"parameters":{}}\0')


def test_the_daemon_client_sends_the_declared_methods():
    """Through the client of shared/client/, on a real socket."""
    assert pathlib.Path(daemon._client_dir()) == REPO / "shared" / "client" / "python"
    methods = []
    # A short path: a UNIX socket path has at most 108 bytes.
    with (tempfile.TemporaryDirectory(prefix="be-") as directory,
          socket.socket(socket.AF_UNIX) as listener):
        listener.bind(os.path.join(directory, "io.tunaos.Fisherman"))
        listener.listen()
        listener.settimeout(10)
        server = threading.Thread(target=_answer, args=(listener, methods), daemon=True)
        server.start()
        client = daemon.Daemon({"socket_dir": directory})
        client.requirements()
        client.probe()
        client.validate({})
        client.configure_target()
        list(client.install({}))
        client.handoff()
        client.cancel()
    assert methods == [f"io.tunaos.Fisherman.{name}" for name in DECLARED["daemon"]]


@pytest.mark.parametrize("operation", OPERATIONS["daemon"])
def test_the_wizard_calls_each_declared_daemon_method(operation):
    """A method that only daemon.py knows is not an operation in use."""
    method = re.sub(r"(?<!^)(?=[A-Z])", "_", operation).lower()
    called = any(
        re.search(rf"daemon(?:\(\))?\.{method}\(", path.read_text(encoding="utf-8"))
        for path in pathlib.Path(core.__file__).parent.glob("*.py")
        if path.name != "daemon.py")
    assert called == (operation in DECLARED["daemon"])


# ─── the daemon backend never falls back to the CLI ──────────────────────

def test_the_daemon_has_no_plan_and_says_so(daemon_only):
    plan, reason = _REAL_REQUEST_PLAN({"disk": "/dev/vdz"})
    assert plan is None
    assert reason


def test_an_unreachable_daemon_is_a_failed_probe(daemon_only):
    result, reason = core.probe()
    assert result is None
    assert REASON in reason
    assert core.backend() == "daemon"


class _Window:
    """What start_install() and the daemon install read of the window."""

    start_install = app.InstallerWindow.start_install
    daemon_config = app.InstallerWindow.daemon_config
    _start_daemon_install = app.InstallerWindow._start_daemon_install
    _new_install_log = app.InstallerWindow._new_install_log
    _daemon_line = app.InstallerWindow._daemon_line
    _finish_daemon_install = app.InstallerWindow._finish_daemon_install
    _dry_run_source = None
    _autoinstall_pending = None
    _install_log = None

    def __init__(self):
        self.shown = []
        self.results = []

    def _install_running(self):
        return False

    def append_log(self, text):
        self.shown.append(text)

    def _show_result(self, ok, cancelled=False, message=None):
        self.results.append((ok, cancelled))
        self.shown.append(message or "")


class _Now:
    """threading.Thread, but the work is done when start() returns."""

    def __init__(self, target, daemon=None):
        self.start = target


@pytest.mark.parametrize("recipe", [
    {"disk": "/dev/vdz"},                        # Install is the first call
    {"disk": "/dev/vdz", "hostname": "tuna"},    # ConfigureTarget is
], ids=["install", "configure-target"])
def test_an_unreachable_daemon_is_a_failed_install(daemon_only, monkeypatch, recipe):
    monkeypatch.setattr(app.GLib, "idle_add", lambda fn, *args: fn(*args))
    monkeypatch.setattr(app.threading, "Thread", _Now)
    window = _Window()
    window.start_install(window, recipe)
    assert window.results == [(False, False)]
    assert REASON in "".join(window.shown)
    assert core.backend() == "daemon"
