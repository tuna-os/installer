"""The COSMIC AT-SPI dump script: empty-tree report and the no-pyatspi path."""

import importlib.util
import pathlib
import sys

SCRIPT = pathlib.Path(__file__).parents[2] / "frontends/cosmic/tests/atspi-dump.py"
EMPTY_LINE = "tree is empty: accesskit registered the window but pushed no widget nodes"


def load():
    spec = importlib.util.spec_from_file_location("cosmic_atspi_dump", SCRIPT)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def app(*frames):
    return {"role": "application", "name": "tuna-installer-cosmic", "children": list(frames)}


def frame(children=(), count=0):
    return {"role": "frame", "name": "", "childCount": count, "children": list(children)}


def test_tree_is_empty():
    m = load()
    assert m.tree_is_empty([app(frame())])
    assert not m.tree_is_empty([app(frame([{"role": "push button", "name": "Continue"}], 1))])
    assert not m.tree_is_empty([app(frame([], 2))])
    assert not m.tree_is_empty([app()])
    assert not m.tree_is_empty([])


def test_summary_reports_empty_tree():
    m = load()
    trees = [app(frame())]
    found, missing = m.check(trees)
    text = m.summary(found, missing, ["a.json"], None, trees)
    assert EMPTY_LINE in text
    assert "childCount=0" in text


def test_summary_nonempty_tree():
    m = load()
    trees = [app(frame([{"role": "push button", "name": "Continue"}], 1))]
    found, missing = m.check(trees)
    text = m.summary(found, missing, ["a.json"], None, trees)
    assert EMPTY_LINE not in text
    assert "button Continue: found" in text


def test_summary_error():
    m = load()
    found, missing = m.check([])
    assert "No tree was dumped" in m.summary(found, missing, [], "boom", [])


def test_main_without_pyatspi(tmp_path, monkeypatch):
    m = load()
    monkeypatch.setitem(sys.modules, "pyatspi", None)
    step = tmp_path / "summary.md"
    monkeypatch.setenv("GITHUB_STEP_SUMMARY", str(step))
    assert not m.main([str(tmp_path / "t.json"), "--timeout", "0.1"])
    assert "No tree was dumped" in step.read_text()
