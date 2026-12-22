"""The COSMIC AT-SPI dump script: empty-tree report and the no-pyatspi path."""

import importlib.util
import json
import pathlib
import sys

import pytest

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


HEADER = {"role": "label", "name": "Step 2 of 9 · Disk"}
CONTINUE = {"role": "push button", "name": "Continue"}
BACK = {"role": "button", "name": "Back"}


def run_once(m, monkeypatch, tmp_path, widgets, *flags):
    """Run main() against a registry that holds one window with widgets."""
    accs = [FakeAcc(w["name"], w["role"]) for w in widgets]
    window = FakeAcc("", "frame", accs)
    desktop = FakeAcc(children=[FakeAcc(m.DEFAULT_APP, "application", [window])])
    fake = type(sys)("pyatspi")
    fake.Registry = type("R", (), {"getDesktop": staticmethod(lambda n: desktop)})
    monkeypatch.setitem(sys.modules, "pyatspi", fake)
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    return m.main([str(tmp_path / "t.json"), "--timeout", "5", *flags])


def test_require_names_passes_when_every_name_is_present(tmp_path, monkeypatch):
    widgets = [HEADER, CONTINUE, BACK]
    assert run_once(load(), monkeypatch, tmp_path, widgets, "--require-names") == 0


@pytest.mark.parametrize(
    ("widgets", "missing"),
    [
        ([CONTINUE, BACK], "header 'Step {n} of {total} · {title}'"),
        ([HEADER, BACK], "button Continue"),
        ([HEADER, CONTINUE], "button Back"),
        # A label with the right text is not a button.
        ([HEADER, CONTINUE, {"role": "label", "name": "Back"}], "button Back"),
    ],
)
def test_require_names_fails_on_a_missing_name(
    tmp_path, monkeypatch, capsys, widgets, missing
):
    assert run_once(load(), monkeypatch, tmp_path, widgets, "--require-names") == 1
    assert f"Missing: {missing}\n" in capsys.readouterr().out


def test_missing_names_are_only_reported_without_the_flag(tmp_path, monkeypatch):
    assert run_once(load(), monkeypatch, tmp_path, [HEADER], "--require-child") == 0


def test_require_names_fails_without_a_tree(tmp_path, monkeypatch):
    m = load()
    monkeypatch.setitem(sys.modules, "pyatspi", None)
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    assert m.main(
        [str(tmp_path / "t.json"), "--timeout", "0.1", "--require-names"]
    ) == 1


def report(m, *pages):
    """The summary for one dumped tree per page, each a list of widgets."""
    trees = [app(frame(widgets, len(widgets))) for widgets in pages]
    found, missing = m.check(trees)
    return m.summary(found, missing, ["t.json"] * len(trees), "", trees)


def test_summary_lists_every_distinct_header():
    other = {"role": "label", "name": "Step 3 of 9 · Encryption"}
    text = report(load(), [HEADER, CONTINUE], [other, BACK], [HEADER])
    assert "- headers: 2 found\n" in text
    assert text.count("  - `Step 2 of 9 · Disk`\n") == 1
    assert text.count("  - `Step 3 of 9 · Encryption`\n") == 1


def test_summary_lists_roles_and_names_when_a_name_is_missing():
    back = {"role": "label", "name": "Back"}
    unnamed = {"role": "panel", "name": ""}
    text = report(load(), [HEADER, CONTINUE, back, unnamed], [back, CONTINUE])
    listing = text.split("Names in the tree (role: name):\n", 1)[1]
    assert listing.split("\n\n")[0].strip().splitlines() == [
        "- `label: Back`",
        "- `label: Step 2 of 9 · Disk`",
        "- `push button: Continue`",
        "- `application: tuna-installer-cosmic`",
    ]


def test_summary_has_no_role_listing_when_nothing_is_missing():
    assert "Names in the tree" not in report(load(), [HEADER, CONTINUE, BACK])


def test_summary_has_no_role_listing_without_a_tree():
    m = load()
    found, missing = m.check([])
    assert "Names in the tree" not in m.summary(found, missing, [], "boom", [])


def test_role_listing_is_capped():
    m = load()
    widgets = [{"role": "label", "name": f"Row {i:03d}"} for i in range(100)]
    widgets.append({"role": "label", "name": "Zone\n" + "x" * 500})
    widgets.append({"role": "toggle button", "name": "Continue"})
    text = report(m, widgets)
    listing = text.split("Names in the tree (role: name):\n", 1)[1]
    rows = [r for r in listing.splitlines() if r.startswith("- `")]
    assert len(rows) == m.MAX_NAMES
    # The cap does not hide a name that has an unexpected role.
    assert rows[0] == "- `toggle button: Continue`"
    # 101 labels, the button and the application node, less the rows shown.
    assert f"- ... and {103 - m.MAX_NAMES} more" in listing

    row = m.named_nodes([app(frame(widgets[100:101], 1))])[-1]
    assert row.startswith("label: Zone xxx")
    assert len(row) <= m.MAX_NAME_LENGTH
