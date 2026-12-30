"""The AT-SPI check of the niri GPU capture (#753).

The dump itself needs a live session; these tests hold the report that
compares the dumped trees with the names in harness.md.
"""

import importlib.util
import json
from pathlib import Path

NIRI = Path(__file__).resolve().parents[2] / "frontends" / "niri"
spec = importlib.util.spec_from_file_location("niri_atspi_dump", NIRI / "tests/gpu/atspi-dump.py")
dump = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dump)


def _node(role, name, *children):
    return {"role": role, "name": name, "children": list(children)}


POPULATED = _node("application", "quickshell", _node(
    "frame", "installer",
    _node("heading", "Create your account"),
    _node("text", "Username"),
    _node("push button", "Back"),
))
EMPTY = _node("application", "quickshell", _node("frame", "installer"))


def _report(tmp_path, **dumps):
    folder = tmp_path / "atspi"
    folder.mkdir()
    for name, record in dumps.items():
        text = record if isinstance(record, str) else json.dumps(record)
        (folder / f"{name.replace('_', '-')}.json").write_text(text, encoding="utf-8")
    return dump.report(tmp_path)


def test_the_expected_names_come_from_the_table_in_harness_md():
    names = dump.expected_names()
    assert "Username" in names and "Recovery Key QR Code" in names
    assert "Name" not in names


def test_a_populated_tree_lists_present_names_with_roles_and_missing_ones(tmp_path):
    text = _report(
        tmp_path,
        page_01={"status": "ok", "tree": POPULATED},
        no_env_page_01={"status": "empty", "tree": EMPTY},
    )
    assert "With QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1: tree not empty" in text
    assert "Without the variable: tree empty" in text
    assert "`Username`: present (text; page-01)" in text
    assert "`Hostname`: missing" in text
    assert "heading: `Create your account`" in text
    assert "push button: `Back`" in text


def test_an_empty_tree_is_reported_as_empty(tmp_path):
    text = _report(tmp_path, page_01={"status": "empty", "tree": EMPTY})
    assert "With QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1: tree empty" in text
    assert "`Username`: missing" in text
    assert "Without the variable: no dump was taken" in text


def test_a_failed_or_cut_off_dump_is_not_read_as_an_empty_tree(tmp_path):
    text = _report(
        tmp_path,
        page_01={"status": "failed", "error": "no accessibility bus"},
        page_02='{"status": "o',
    )
    assert "With QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1: dump tool failed" in text
    assert "no accessibility bus" in text
    assert "tree empty" not in text
    assert "`Username`: unknown" in text
