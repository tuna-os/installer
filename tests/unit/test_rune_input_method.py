"""The CI step that types Japanese into the frontends on Rune (input-method.py)."""
import importlib.util
import subprocess
import sys
import types
from pathlib import Path

import pytest

yaml = pytest.importorskip("yaml")

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "cargo-test-gnome-rune.yml"
SCRIPT = ROOT / "shared" / "wizard" / "scripts" / "input-method.py"
PACKAGES = {"fcitx5", "fcitx5-anthy", "xdotool", "python3-gi", "gir1.2-gtk-3.0",
            "python3-pil", "python3-pyatspi"}


def test_every_frontend_gets_japanese_typed_into_its_name_fields():
    workflow = yaml.safe_load(WORKFLOW.read_text())
    job = workflow["jobs"]["test"]
    steps = job["steps"]
    (step,) = [s for s in steps if "input-method.py" in s.get("run", "")]

    assert job["strategy"]["matrix"]["desktop"] == [
        "gnome", "kde", "cosmic", "niri", "xfce", "pantheon"]
    assert "if" not in step and "continue-on-error" not in step
    assert step["timeout-minutes"] < job["timeout-minutes"]
    assert "dbus-run-session" in step["run"] and '"$BINARY" input-method' in step["run"]
    installed = {word for s in steps if "apt-get install" in s.get("run", "")
                 for word in s["run"].split()}
    assert PACKAGES <= installed
    (upload,) = [s for s in steps if "upload-artifact" in s.get("uses", "")]
    assert "${{ matrix.desktop }}-rune/input-method/" in upload["with"]["path"]
    assert workflow["permissions"] == {"contents": "read"}
    assert SCRIPT.is_file()


class Bus:
    """A session bus on which Fcitx 5 takes its name only after a few looks."""

    def __init__(self, looks, exit_code=None):
        self.looks, self.exit_code, self.activated = looks, exit_code, False

    def run(self, command, **_):
        owned = self.looks <= 0
        if command[0] == "fcitx5-remote":
            # Asking a name that nobody owns makes D-Bus start a second Fcitx 5.
            self.activated |= not owned
            answer = "" if self.activated else "anthy\n"
        else:
            assert "org.freedesktop.DBus.NameHasOwner" in command
            self.looks -= 1
            answer = f"   boolean {str(owned).lower()}\n"
        return subprocess.CompletedProcess(command, 0, answer)

    def popen(self, *_, **__):
        return types.SimpleNamespace(poll=lambda: self.exit_code, kill=lambda: None)


def script(monkeypatch, bus):
    """input-method.py, with this bus and without the desktop's Python modules."""
    for name in ("pyatspi", "PIL", "PIL.ImageGrab"):
        stub = types.ModuleType(name)
        stub.ImageGrab = None
        monkeypatch.setitem(sys.modules, name, stub)
    spec = importlib.util.spec_from_file_location("input_method", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    monkeypatch.setattr(module.subprocess, "run", bus.run)
    monkeypatch.setattr(module.subprocess, "Popen", bus.popen)
    monkeypatch.setattr(module.time, "sleep", lambda _: None)
    monkeypatch.setattr(module, "WAIT", 1)
    return module


def test_fcitx_is_not_asked_before_it_owns_its_name(monkeypatch, tmp_path):
    bus = Bus(looks=3)
    script(monkeypatch, bus).start_input_method(tmp_path, None)
    assert not bus.activated


def test_an_fcitx_that_exits_is_reported_at_once(monkeypatch, tmp_path):
    bus = Bus(looks=10**9, exit_code=1)
    with pytest.raises(SystemExit, match="exited"):
        script(monkeypatch, bus).start_input_method(tmp_path, None)
    assert not bus.activated
