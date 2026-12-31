"""shared/wizard/scripts/variants.sh, with a stand-in for a frontend."""
import os
import subprocess
import sys
from pathlib import Path

import pytest

pytest.importorskip("PIL")

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "shared" / "wizard" / "scripts"
VARIANTS = ["contrast", "dark", "scale2", "small"]

# Draws a picture that depends on what it is told, but not on what it is told to ignore.
STUB = """#!{python}
import os, sys
from PIL import Image
if sys.argv[1:] == ["--list-pages"]:
    sys.exit(print("welcome done"))
option = lambda name: sys.argv[sys.argv.index(name) + 1]
seen = [option("--size"), option("--scale"), option("--theme"),
        os.environ.get("RUNE_INCREASE_CONTRAST", "")]
for at in {ignored}:
    seen[at] = ""
shade = sum(map(ord, "|".join(seen))) % 256
image = Image.new("RGB", (100, 100))
image.putdata([(n % 256, n // 100, shade) for n in range(10000)])
image.save(option("--snap"))
"""


def run(tmp_path, ignored=(), missing=""):
    binary = tmp_path / "frontend"
    binary.write_text(STUB.format(python=sys.executable, ignored=list(ignored)))
    binary.chmod(0o755)
    env = dict(os.environ, PYTHON=sys.executable)
    for name in ("SIZE", "SCALE", "THEME", "RUNE_INCREASE_CONTRAST"):
        env.pop(name, None)
    subprocess.run([SCRIPTS / "capture.sh", binary, tmp_path / "default"], check=True, env=env)
    for picture in (tmp_path / "default").glob(missing or "nothing"):
        picture.unlink()
    return subprocess.run([SCRIPTS / "variants.sh", binary, tmp_path / "default", tmp_path / "out"],
                          env=env, capture_output=True, text=True)


def test_every_variant_is_pictured(tmp_path):
    done = run(tmp_path)
    assert done.returncode == 0, done.stdout + done.stderr
    assert sorted(path.name for path in (tmp_path / "out").iterdir()) == VARIANTS
    assert all((tmp_path / "out" / name / "01-welcome.png").exists() for name in VARIANTS)


@pytest.mark.parametrize("at, name", list(enumerate(["small", "scale2", "dark", "contrast"])))
def test_a_setting_that_changes_nothing_fails(tmp_path, at, name):
    done = run(tmp_path, ignored=[at])
    assert done.returncode != 0
    assert f"FAIL: {name} " in done.stderr


# Every page, or only the last: the pages before it already differ from the default.
@pytest.mark.parametrize("missing", ["*.png", "02-done.png"])
def test_a_missing_default_picture_fails(tmp_path, missing):
    done = run(tmp_path, missing=missing)
    assert done.returncode != 0
    assert "FAIL: no default picture " in done.stderr


def test_ci_pictures_the_variants_and_keeps_them():
    workflow = ROOT / ".github" / "workflows" / "cargo-test-gnome-rune.yml"
    text = workflow.read_text(encoding="utf-8")
    assert 'variants.sh "$BINARY" pictures pictures-variants' in text
    assert "${{ matrix.desktop }}-rune/pictures-variants/" in text
