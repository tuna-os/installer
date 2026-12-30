"""The AT-SPI check of the niri GPU capture (#753).

A real dump needs a live session; these tests hold the dump's status, with a
stubbed pyatspi, and the report that compares the trees with harness.md.
"""

import importlib.util
import json
import os
import subprocess
import sys
import types
from pathlib import Path

import pytest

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


class _Acc:
    """A stand-in accessible. `broken` names the read that raises."""

    def __init__(self, role, name, *children, pid=None, broken=None):
        self.role, self._name, self.children = role, name, list(children)
        self.pid, self.broken = pid, broken

    def _read(self, what, value):
        if self.broken == what:
            raise RuntimeError("atspi_error: timeout from dbind")
        return value

    def getRoleName(self):
        return self._read("role", self.role)

    name = property(lambda self: self._read("name", self._name))
    childCount = property(lambda self: self._read("childCount", len(self.children)))

    def getChildAtIndex(self, i):
        return self._read("child", self.children[i])

    def get_process_id(self):
        return self._read("pid", self.pid)


def _take(monkeypatch, apps, pid=None):
    desktop = _Acc("desktop frame", "main", *apps)
    registry = types.SimpleNamespace(getDesktop=lambda _: desktop)
    monkeypatch.setitem(sys.modules, "pyatspi", types.SimpleNamespace(Registry=registry))
    monkeypatch.setattr(dump, "check_bus", lambda: True)
    return dump.take(os.getpid() if pid is None else pid)


def _app(*windows, **kwargs):
    kwargs.setdefault("pid", os.getpid())
    return _Acc("application", "quickshell", *windows, **kwargs)


@pytest.mark.parametrize("app", [
    _app(broken="childCount"),
    _app(broken="role"),
    _app(_Acc("frame", "installer"), broken="child"),
    _app(_Acc("frame", "installer", broken="childCount")),
    _app(None),
    _app(broken="pid"),
], ids=["count", "role", "child", "window", "null-child", "pid"])
def test_a_tree_that_cannot_be_read_is_failed_not_empty(monkeypatch, app):
    record = _take(monkeypatch, [app])
    assert record["status"] == "failed", record
    assert record["error"]


def test_a_window_without_widgets_is_empty_and_with_widgets_ok(monkeypatch):
    assert _take(monkeypatch, [_app(_Acc("frame", "installer"))])["status"] == "empty"
    assert _take(monkeypatch, [])["status"] == "empty"
    full = _app(_Acc("frame", "installer", _Acc("text", "Username")))
    assert _take(monkeypatch, [full])["status"] == "ok"


def test_another_quickshell_on_the_bus_is_not_dumped_in_its_place(monkeypatch):
    old = _app(_Acc("frame", "installer", _Acc("text", "Username")), pid=1)
    record = _take(monkeypatch, [old])
    assert record["status"] == "failed", record
    assert not record.get("tree")


@pytest.mark.parametrize("zombie", [False, True], ids=["gone", "zombie"])
def test_a_quickshell_that_is_not_running_is_failed(monkeypatch, zombie):
    child = subprocess.Popen(["true"])
    if zombie:
        os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOWAIT)
    else:
        child.wait()
    record = _take(monkeypatch, [], pid=child.pid)
    child.wait()
    assert record["status"] == "failed", record
    assert "not running" in record["error"]


def test_a_quickshell_that_exits_during_the_dump(monkeypatch):
    for app, status in (
        (_app(_Acc("frame", "installer")), "failed"),
        (_app(_Acc("frame", "installer", _Acc("text", "Username"))), "ok"),
    ):
        states = iter([True, False])
        monkeypatch.setattr(dump, "running", lambda pid: next(states))
        record = _take(monkeypatch, [app])
        assert record["status"] == status, record
        assert "exited during the dump" in json.dumps(record)


def test_a_tree_cut_at_the_depth_limit_is_marked(monkeypatch):
    node = _Acc("panel", "")
    for _ in range(50):
        node = _Acc("panel", "", node)
    record = _take(monkeypatch, [_app(node)])
    assert "cut at depth" in json.dumps(record)


def test_read_errors_are_listed_and_qualify_the_missing_names(tmp_path):
    broken = {"role": "panel", "name": "", "children": [],
              "error": "atspi_error: timeout from dbind"}
    tree = _node("application", "quickshell", _node(
        "frame", "installer", _node("text", "Username"), broken))
    text = _report(tmp_path, page_01={"status": "ok", "tree": tree})
    assert "page-01 incomplete: atspi_error: timeout from dbind" in text
    assert "`Username`: present" in text
    assert "`Hostname`: not seen (some dumps are incomplete)" in text
    assert "`Hostname`: missing" not in text


def test_a_failed_page_also_qualifies_the_missing_names(tmp_path):
    text = _report(
        tmp_path,
        page_01={"status": "empty", "tree": EMPTY},
        page_02={"status": "failed", "error": "the dump hung or crashed"},
    )
    assert "tree empty in the dumps that were read" in text
    assert "`Username`: not seen (some dumps are incomplete)" in text
