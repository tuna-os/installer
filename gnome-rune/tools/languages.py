#!/usr/bin/env python3
"""Writes data/languages.json from the language table of the GTK frontend.

    python3 gnome-rune/tools/languages.py [--check]

Both GNOME frontends show the same names, and bootc_installer/core/languages.py
is where they are edited. tests/unit/test_gnome_rune.py runs --check.
"""
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(HERE.parent), str(HERE.parent / "shared" / "python")]

from bootc_installer.core import languages  # noqa: E402

OUT = HERE / "data" / "languages.json"


def table() -> str:
    # GnomeDesktop fills names that the table does not have, on some hosts
    # only. Without it the output is the same everywhere.
    languages.GnomeDesktop = None
    rows = [[code, languages.language_name(code)] for code in languages.all_locale]
    rows.sort(key=lambda row: (row[1].casefold(), row[0]))
    return "[\n" + ",\n".join(json.dumps(r, ensure_ascii=False) for r in rows) + "\n]\n"


if __name__ == "__main__":
    text = table()
    if "--check" in sys.argv[1:]:
        sys.exit(0 if OUT.read_text(encoding="utf-8") == text else f"{OUT} is out of date: run {sys.argv[0]}")
    OUT.write_text(text, encoding="utf-8")
