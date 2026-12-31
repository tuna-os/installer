"""The CI step that types Japanese into the frontends on Rune (input-method.py)."""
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
