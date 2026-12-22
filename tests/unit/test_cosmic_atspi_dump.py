"""The COSMIC AT-SPI dump script: empty-tree report and the no-pyatspi path."""

import importlib.util
import json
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


def test_widget_node_count_excludes_window_frames():
    m = load()
    button = {"role": "push button", "name": "Continue", "children": []}
    label = {"role": "text", "name": "Welcome", "children": []}
    group = {"role": "panel", "name": "", "children": [label]}
    trees = [app(frame([button, group], 2))]
    assert m.widget_node_count(trees) == 3
    assert m.widget_node_count([app(frame())]) == 0


def test_summary_reports_empty_tree():
    m = load()
    trees = [app(frame())]
    found, missing = m.check(trees)
    text = m.summary(found, missing, ["a.json"], None, trees)
    assert EMPTY_LINE in text
    assert "non-window child nodes: 0" in text
    assert "childCount=0" in text


def test_summary_nonempty_tree():
    m = load()
    trees = [app(frame([{"role": "push button", "name": "Continue"}], 1))]
    found, missing = m.check(trees)
    text = m.summary(found, missing, ["a.json"], None, trees)
    assert EMPTY_LINE not in text
    assert "non-window child nodes: 1" in text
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


def test_require_child_fails_without_a_tree(tmp_path, monkeypatch):
    m = load()
    monkeypatch.setitem(sys.modules, "pyatspi", None)
    assert m.main(
        [str(tmp_path / "t.json"), "--timeout", "0.1", "--require-child"]
    ) == 1


class FakeAcc:
    def __init__(self, name="", role="frame", children=(), count=None):
        self.name = name
        self._role = role
        self._children = list(children)
        self.childCount = len(self._children) if count is None else count

    def getRoleName(self):
        return self._role

    def getState(self):
        return self

    def getStates(self):
        return []

    def getChildAtIndex(self, i):
        return self._children[i]


def run_watch(m, monkeypatch, tmp_path, page_at, ends):
    """Run main(--watch) on a fake clock. page_at(t) names the page shown."""
    clock = [0.0]
    monkeypatch.setattr(m.time, "monotonic", lambda: clock[0])
    monkeypatch.setattr(m.time, "sleep", lambda s: clock.__setitem__(0, clock[0] + s))

    class Desktop:
        @property
        def childCount(self):
            return 1 if clock[0] < ends else 0

        def getChildAtIndex(self, i):
            page = FakeAcc(page_at(clock[0]), "page")
            return FakeAcc("tuna-installer-cosmic", "application", [page])

    fake = type(sys)("pyatspi")
    fake.Registry = type("R", (), {"getDesktop": staticmethod(lambda n: Desktop())})
    monkeypatch.setitem(sys.modules, "pyatspi", fake)
    step = tmp_path / "summary.md"
    monkeypatch.setenv("GITHUB_STEP_SUMMARY", str(step))
    out = tmp_path / "t.json"
    assert m.main([str(out), "--watch", "--timeout", "100"]) == 0
    return step.read_text()


def test_dump_node_records_child_count():
    m = load()
    node = m.dump_node(FakeAcc("x", "frame", [FakeAcc("c", "button")], count=3))
    assert node["childCount"] == 3
    assert node["children"][0]["name"] == "c"


def test_final_waits_three_seconds_on_new_page(tmp_path, monkeypatch):
    m = load()
    # Page changes at t=2.9; the app exits before the new page held 3 s.
    run_watch(m, monkeypatch, tmp_path, lambda t: "A" if t < 2.9 else "B", ends=5.0)
    assert not (tmp_path / "t-final.json").exists()


def test_final_is_the_last_stable_page(tmp_path, monkeypatch):
    m = load()
    run_watch(m, monkeypatch, tmp_path, lambda t: "A" if t < 2.9 else "B", ends=8.0)
    final = json.loads((tmp_path / "t-final.json").read_text())
    assert final["children"][0]["name"] == "B"


def test_numbering_is_contiguous_with_final(tmp_path, monkeypatch):
    m = load()

    def page(t):
        return "A" if t < 4.0 else "B" if t < 4.4 else "C"

    text = run_watch(m, monkeypatch, tmp_path, page, ends=9.0)
    names = sorted(p.name for p in tmp_path.glob("t-*.json"))
    assert names == ["t-01.json", "t-02.json", "t-03.json", "t-final.json"]
    assert "Dumped 3 tree(s)." in text
    final = json.loads((tmp_path / "t-final.json").read_text())
    assert final["children"][0]["name"] == "C"
