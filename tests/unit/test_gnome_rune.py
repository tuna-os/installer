"""gnome-rune draws the GTK frontend's interface files, so what it reads from them stays true."""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
RUNE = ROOT / "gnome-rune"


def test_languages_are_up_to_date():
    done = subprocess.run(
        [sys.executable, RUNE / "tools" / "languages.py", "--check"],
        capture_output=True, text=True)
    assert done.returncode == 0, done.stdout + done.stderr


def test_interface_files_are_the_gtk_frontends():
    source = (RUNE / "src" / "files.rs").read_text(encoding="utf-8")
    shared = re.findall(r'include_str!\("\.\./\.\./(bootc_installer/gtk/[^"]+)"\)', source)
    assert shared
    missing = [name for name in shared if not (ROOT / name).is_file()]
    assert not missing
    copies = {p.name for p in (RUNE / "data").glob("*.blp")} & {
        p.name for p in (ROOT / "bootc_installer" / "gtk").glob("*.blp")}
    assert not copies, "gnome-rune has its own copy of an interface file"
