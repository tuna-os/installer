"""The Japanese font check of shared/wizard/scripts/audit.py, with a stand-in for a frontend."""
import importlib.util
import shutil
import sys
from pathlib import Path

import pytest

pytest.importorskip("PIL")
pytestmark = pytest.mark.skipif(not shutil.which("fc-list"), reason="needs fontconfig")

SCRIPT = Path(__file__).resolve().parents[2] / "shared" / "wizard" / "scripts" / "audit.py"
spec = importlib.util.spec_from_file_location("rune_page_audit", SCRIPT)
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)

# Draws a block for the row, another one when the check has taken fonts away.
STUB = """#!{python}
import os, sys
from PIL import Image, ImageDraw
image = Image.new("RGB", (100, 200), "white")
left = {left} if os.environ.get("FONTCONFIG_FILE", "").endswith("no-japanese.conf") else 10
ImageDraw.Draw(image).rectangle((left, {top}, left + 20, {bottom}), fill="black")
image.save(sys.argv[sys.argv.index("--snap") + 1])
"""


def stub(tmp_path, left, top=150, bottom=165):
    binary = tmp_path / "frontend"
    binary.write_text(STUB.format(python=sys.executable, left=left, top=top, bottom=bottom))
    binary.chmod(0o755)
    return binary


def test_a_row_that_needs_a_japanese_font_passes(tmp_path):
    assert audit.japanese(stub(tmp_path, left=40)) is None


def test_a_row_drawn_alike_without_japanese_fonts_fails(tmp_path):
    assert "no Japanese font" in audit.japanese(stub(tmp_path, left=10))


def test_a_difference_beyond_one_row_fails(tmp_path):
    assert "more than the Japanese row" in audit.japanese(stub(tmp_path, left=40, top=20))


# A release build, as in a Flatpak: it has no --snap and would open a window instead.
NO_SNAP = """#!{python}
import sys
if sys.argv[1:] != ["--list-pages"]:
    sys.exit("opened a window")
print("welcome")
"""


def test_a_build_without_snap_is_audited_without_running_it_for_japanese(tmp_path, monkeypatch):
    from PIL import Image

    binary = tmp_path / "frontend"
    binary.write_text(NO_SNAP.format(python=sys.executable))
    binary.chmod(0o755)
    picture = Image.new("RGB", (100, 100))
    picture.putdata([(n % 256, n // 100, 0) for n in range(10000)])
    picture.save(tmp_path / "01-welcome.png")
    monkeypatch.setattr(sys, "argv", ["audit.py", "--no-snap", str(binary), str(tmp_path)])
    with pytest.raises(SystemExit) as stop:
        audit.main()
    assert stop.value.code == 0


def test_the_flatpak_pictures_say_that_the_bundle_has_no_snap():
    script = SCRIPT.with_name("flatpak-pictures.sh").read_text(encoding="utf-8")
    assert 'audit.py" --no-snap "$binary" "$out"' in script
