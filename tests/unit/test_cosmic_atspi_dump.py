"""The COSMIC AT-SPI dump script reports an empty tree and always exits 0."""

import importlib.util
import pathlib
import sys

SCRIPT = pathlib.Path(__file__).parents[2] / "frontends/cosmic/tests/atspi-dump.py"
EMPTY_LINE = "tree is empty: accesskit registered the window but pushed no widget nodes"


def load():
    spec = importlib.util.spec_from_file_location("atspi_dump", SCRIPT)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def app(*frames):
    return {"role": "application", "name": "x", "children": list(frames)}


def frame(children=(), count=0):
    return {"role": "frame", "name": "", "children": list(children), "childCount": count}


def test_tree_is_empty():
    m = load()
    assert m.tree_is_empty([app(frame())])
    assert not m.tree_is_empty([app(frame([{"role": "label", "name": "a"}], 1))])
    assert not m.tree_is_empty([app(frame([], 2))])
    assert not m.tree_is_empty([app()])


def test_summary_empty_and_nonempty():
    m = load()
    empty = [app(frame())]
    text = m.summary(*m.check(empty), ["a.json"], None, empty)
    assert EMPTY_LINE in text
    assert "childCount=0" in text
    full = [
        app(
            frame(
                [
                    {"role": "label", "name": "Step 1 of 3 · Welcome", "children": []},
                    {"role": "push button", "name": "Continue", "children": []},
                ],
                2,
            )
        )
    ]
    found, missing = m.check(full)
    assert EMPTY_LINE not in m.summary(found, missing, ["a.json"], None, full)
    assert missing == ["button Back"]


def test_summary_error():
    m = load()
    found, missing = m.check([])
    assert "No tree was dumped" in m.summary(found, missing, [], "boom", [])


def test_main_without_pyatspi(tmp_path, monkeypatch):
    m = load()
    monkeypatch.setitem(sys.modules, "pyatspi", None)
    summ = tmp_path / "summary.md"
    monkeypatch.setenv("GITHUB_STEP_SUMMARY", str(summ))
    assert m.main([str(tmp_path / "tree.json"), "--timeout", "0.1"]) == 0
    assert "No tree was dumped" in summ.read_text()
