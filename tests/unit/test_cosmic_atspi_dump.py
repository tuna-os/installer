"""The COSMIC AT-SPI dump script's empty-tree report, without D-Bus or a display."""

import importlib.util
import sys
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[2] / "frontends/cosmic/tests/atspi-dump.py"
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


def render(mod, trees):
    found, missing = mod.check(trees)
    return mod.summary(found, missing, ["t.json"], None, trees)


def test_tree_is_empty():
    mod = load()
    assert mod.tree_is_empty([app(frame())])
    assert not mod.tree_is_empty([app(frame([{"role": "push button", "name": "Back"}], 1))])
    assert not mod.tree_is_empty([app(frame(count=3))])
    assert not mod.tree_is_empty([app()])
    assert not mod.tree_is_empty([])


def test_summary_reports_empty_tree():
    mod = load()
    text = render(mod, [app(frame())])
    assert EMPTY_LINE in text
    assert "childCount=0" in text


def test_summary_non_empty_tree():
    mod = load()
    button = {"role": "push button", "name": "Back", "children": []}
    text = render(mod, [app(frame([button], 1))])
    assert EMPTY_LINE not in text
    assert "button Back: found" in text


def test_summary_error():
    mod = load()
    found, missing = mod.check([])
    assert "No tree was dumped" in mod.summary(found, missing, [], "boom", [])


def test_main_without_pyatspi(monkeypatch, tmp_path):
    mod = load()
    monkeypatch.setitem(sys.modules, "pyatspi", None)
    step = tmp_path / "step.md"
    monkeypatch.setenv("GITHUB_STEP_SUMMARY", str(step))
    assert mod.main([str(tmp_path / "out.json"), "--timeout", "0.1"]) == 0
    assert "No tree was dumped" in step.read_text()
