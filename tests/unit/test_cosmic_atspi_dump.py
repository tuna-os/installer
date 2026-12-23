"""The COSMIC AT-SPI dump script: empty-tree report and the no-pyatspi path."""

import importlib.util
import json
import pathlib
import re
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
    def __init__(self, name="", role="frame", children=(), count=None, states=()):
        self.name = name
        self._states = list(states)
        self._role = role
        self._children = list(children)
        self.childCount = len(self._children) if count is None else count

    def getRoleName(self):
        return self._role

    def getState(self):
        return self

    def getStates(self):
        return self._states

    def getChildAtIndex(self, i):
        return self._children[i]


def run_watch(m, monkeypatch, tmp_path, page_at, ends, walk_cost=0.0):
    """Run main(--watch) on a fake clock. page_at(t) names the page shown.

    Reading one tree takes walk_cost seconds.
    """
    clock = [0.0]
    monkeypatch.setattr(m.time, "monotonic", lambda: clock[0])
    monkeypatch.setattr(m.time, "sleep", lambda s: clock.__setitem__(0, clock[0] + s))

    class Desktop:
        @property
        def childCount(self):
            return 1 if clock[0] < ends else 0

        def getChildAtIndex(self, i):
            page = FakeAcc(page_at(clock[0]), "page")
            clock[0] += walk_cost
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


def test_watch_sees_every_page_when_the_tree_is_slow_to_read(tmp_path, monkeypatch):
    """The capture mode holds a page for 0.7 s (SETTLE_MS); a walk took up to 0.54 s."""
    m = load()
    run_watch(
        m, monkeypatch, tmp_path, lambda t: f"page {int(t / 0.7)}", ends=14.0, walk_cost=0.54
    )
    dumps = [json.loads(p.read_text()) for p in tmp_path.glob("t-*.json")]
    seen = {d["children"][0]["name"] for d in dumps}
    assert seen == {f"page {i}" for i in range(20)}


HEADER = {"role": "label", "name": "Step 2 of 9 · Disk"}
CONTINUE = {"role": "push button", "name": "Continue"}
BACK = {"role": "button", "name": "Back"}


def run_once(m, monkeypatch, tmp_path, widgets, *flags):
    """Run main() against a registry that holds one window with widgets."""
    accs = [FakeAcc(w["name"], w["role"], states=w.get("states", ())) for w in widgets]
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


SRC = SCRIPT.parents[1] / "src"

PAGE_RS = """
impl Page {{
    pub const ORDER: [Page; {count}] = [
        Page::Welcome,
        // Page::Ghost is not a page.
        Page::Disk,
        Page::Done,
    ];
    pub const fn slug(self) -> &'static str {{
        match self {{ Page::Welcome => "welcome", _ => "x" }}
    }}
    pub const fn title(self) -> &'static str {{
        use ui::copy;
        match self {{
            Page::Welcome => copy::PAGE_WELCOME,
            Page::Disk => copy::DISK_TITLE,
            {done}
        }}
    }}
}}
impl Group {{
    pub const fn title(self) -> &'static str {{
        match self {{ Group::Start => copy::RAIL_START }}
    }}
}}
"""
UI_RS = r"""
pub mod copy {
    pub const PAGE_WELCOME: &str = "Welcome";
    pub const DISK_TITLE: &str =
        "Pick \u{b7} \"disk\"";
    pub const PAGE_DONE: &str = "Finished";
}
"""
DONE_ARM = "Page::Done => copy::PAGE_DONE,"


def source(tmp_path, count=3, done=DONE_ARM):
    (tmp_path / "main.rs").write_text(PAGE_RS.format(count=count, done=done))
    (tmp_path / "ui.rs").write_text(UI_RS)
    return tmp_path


def headers(titles):
    return [
        {"role": "label", "name": f"Step {i} of {len(titles)} · {title}"}
        for i, title in enumerate(titles, 1)
    ]


def test_expected_titles_come_from_the_page_order_and_the_copy(tmp_path):
    assert load().expected_titles(source(tmp_path)) == {
        "Welcome": "Welcome",
        "Disk": 'Pick · "disk"',
        "Done": "Finished",
    }


def test_expected_titles_leave_out_the_named_pages(tmp_path):
    titles = load().expected_titles(source(tmp_path), {"Disk": "a splash"})
    assert list(titles) == ["Welcome", "Done"]


def test_an_exclusion_that_names_no_page_is_an_error(tmp_path):
    with pytest.raises(ValueError, match="Ghost"):
        load().expected_titles(source(tmp_path), {"Ghost": "gone"})


@pytest.mark.parametrize(
    "change", [{"count": 4}, {"done": ""}, {"done": "Page::Done => copy::NOPE,"}]
)
def test_a_source_the_check_cannot_read_is_an_error(tmp_path, change):
    """A parse that loses a page must not make the check pass."""
    with pytest.raises(ValueError):
        load().expected_titles(source(tmp_path, **change))


def test_expected_titles_of_the_real_source():
    titles = load().expected_titles(SRC)
    assert titles["TryOrInstall"] == "Welcome"
    assert titles["Done"] == "Finished"
    assert len(titles) == len(set(titles.values())), "a shared title hides a lost page"


def test_require_page_titles_passes_when_every_page_has_its_header(tmp_path, monkeypatch):
    m = load()
    widgets = headers(m.expected_titles(SRC).values())
    assert run_once(m, monkeypatch, tmp_path, widgets, "--require-page-titles") == 0


def test_require_page_titles_names_the_one_page_without_a_header(
    tmp_path, monkeypatch, capsys
):
    m = load()
    titles = m.expected_titles(SRC)
    lost = titles.pop("Eula")
    # The title elsewhere on the page is not the step header.
    widgets = [*headers(titles.values()), {"role": "label", "name": lost}, CONTINUE, BACK]
    flags = ("--require-names", "--require-page-titles")
    assert run_once(m, monkeypatch, tmp_path, widgets, *flags) == 1
    out = capsys.readouterr().out
    assert f"- page titles: {len(titles)} of {len(titles) + 1} in a step header" in out
    assert f"Pages without a step header: Eula (`{lost}`)\n" in out


def test_require_page_titles_fails_without_a_tree(tmp_path, monkeypatch):
    m = load()
    monkeypatch.setitem(sys.modules, "pyatspi", None)
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    assert m.main(
        [str(tmp_path / "t.json"), "--timeout", "0.1", "--require-page-titles"]
    ) == 1


FIELDS = [
    {"role": "entry", "name": "Username"},
    {"role": "text", "name": "Full name"},
    {"role": "password text", "name": "Password"},
    {"role": "password text", "name": "Confirm password"},
    {"role": "entry", "name": "Computer name"},
]


def test_require_fields_passes_when_every_field_is_present(tmp_path, monkeypatch):
    assert run_once(load(), monkeypatch, tmp_path, FIELDS, "--require-fields") == 0


@pytest.mark.parametrize("lost", range(len(FIELDS)))
def test_require_fields_names_the_missing_field_and_the_roles(
    tmp_path, monkeypatch, capsys, lost
):
    # The visible caption next to the field is a label, not the field.
    name = FIELDS[lost]["name"]
    widgets = [*FIELDS[:lost], {"role": "label", "name": name}, *FIELDS[lost + 1:]]
    flags = ("--require-child", "--require-fields")
    assert run_once(load(), monkeypatch, tmp_path, widgets, *flags) == 1
    out = capsys.readouterr().out
    assert f"Missing text fields: {name}\n" in out
    assert f"- `label: {name}`\n" in out


def test_missing_fields_do_not_fail_without_the_flag(tmp_path, monkeypatch):
    assert run_once(load(), monkeypatch, tmp_path, [CONTINUE], "--require-child") == 0


def test_require_fields_reads_every_dump():
    m = load()
    trees = [app(frame([field], 1)) for field in FIELDS]
    assert m.missing_fields(trees) == []
    assert m.missing_fields(trees[1:]) == ["Username"]


def test_require_fields_fails_without_a_tree(tmp_path, monkeypatch):
    m = load()
    monkeypatch.setitem(sys.modules, "pyatspi", None)
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    assert m.main(
        [str(tmp_path / "t.json"), "--timeout", "0.1", "--require-fields"]
    ) == 1


def test_the_required_fields_are_labels_of_the_account_page():
    ui_rs = (SRC / "ui.rs").read_text()
    for name in load().FIELDS:
        assert re.search(rf'const (ACCOUNT|OPTIONS)_\w+: &str = "{name}";', ui_rs), name


CONTROLS = [
    {"role": "progress bar", "name": "Checking your connection"},
    *(
        {"role": "check box", "name": name, "states": ["checkable"]}
        for name in (
            "I have read and accept the Terms of Use",
            "I have saved my recovery key",
            "Show passphrase",
            "Show passwords",
        )
    ),
    *(
        {"role": "radio button", "name": name, "states": states}
        for chosen, other in (
            ("Capture Desktop › Stable", "Capture Desktop › Beta"),
            ("Deutsch (DE)", "English (US)"),
            ("German (de)", "French (fr)"),
            ("Berlin (Europe)", "Paris (Europe)"),
            ("Samsung SSD 870 EVO 500GB", "Extreme SSD"),
            ("Install to Free Space", "Use Entire Disk"),
            ("Passphrase", "No encryption"),
            ("btrfs", "ext4"),
        )
        for name, states in ((chosen, ["checkable", "checked"]), (other, ["checkable"]))
    ),
]


def test_require_controls_passes_when_every_control_is_present(tmp_path, monkeypatch):
    assert run_once(load(), monkeypatch, tmp_path, CONTROLS, "--require-controls") == 0


@pytest.mark.parametrize(
    ("lost", "missing"),
    [
        (0, "progress bar with a name"),
        (1, "check box I have read and accept the Terms of Use"),
        (2, "check box I have saved my recovery key"),
        (3, "check box Show passphrase"),
        (4, "check box Show passwords"),
        (5, "radio button Capture Desktop › Stable"),
        (7, "radio button Deutsch (DE)"),
        (9, "radio button German (de)"),
        (11, "radio button Berlin (Europe)"),
        (13, "radio button Samsung SSD 870 EVO 500GB"),
        (14, "radio button Extreme SSD"),
        (15, "radio button Install to Free Space"),
        (16, "radio button Use Entire Disk"),
        (17, "radio button Passphrase"),
        (18, "radio button No encryption"),
        (19, "radio button btrfs"),
        (20, "radio button ext4"),
    ],
)
def test_require_controls_names_the_missing_control_and_the_roles(
    tmp_path, monkeypatch, capsys, lost, missing
):
    # The visible text next to the control is a label, not the control.
    name = CONTROLS[lost]["name"]
    widgets = [*CONTROLS[:lost], {"role": "label", "name": name}, *CONTROLS[lost + 1:]]
    flags = ("--require-child", "--require-controls")
    assert run_once(load(), monkeypatch, tmp_path, widgets, *flags) == 1
    out = capsys.readouterr().out
    assert f"Missing controls: {missing}\n" in out
    assert f"- `label: {name}`\n" in out


def test_a_progress_bar_without_a_name_does_not_count():
    m = load()
    nameless = [{"role": "progress bar", "name": name} for name in ("", " ")]
    trees = [app(frame([*CONTROLS[1:], *nameless]))]
    assert m.missing_controls(trees) == ["progress bar with a name"]


@pytest.mark.parametrize(
    ("index", "states", "missing"),
    [
        (1, [], "check box I have read and accept the Terms of Use (not checkable)"),
        (13, ["checkable"], "radio button Samsung SSD 870 EVO 500GB (not checked)"),
        # The states that the button of the pinned list gives on its own.
        (14, ["selectable"], "radio button Extreme SSD (not checkable)"),
        (14, ["checkable", "checked"], "radio button Extreme SSD (checked)"),
    ],
)
def test_a_control_without_its_state_does_not_count(
    tmp_path, monkeypatch, capsys, index, states, missing
):
    widgets = [*CONTROLS]
    widgets[index] = {**CONTROLS[index], "states": states}
    assert run_once(load(), monkeypatch, tmp_path, widgets, "--require-controls") == 1
    assert f"Missing controls: {missing}\n" in capsys.readouterr().out


def test_missing_controls_do_not_fail_without_the_flag(tmp_path, monkeypatch):
    assert run_once(load(), monkeypatch, tmp_path, [CONTINUE], "--require-child") == 0


def test_require_controls_reads_every_dump():
    m = load()
    trees = [app(frame([control], 1)) for control in CONTROLS]
    assert m.missing_controls(trees) == []
    assert m.missing_controls(trees[1:]) == ["progress bar with a name"]


def test_require_controls_fails_without_a_tree(tmp_path, monkeypatch):
    m = load()
    monkeypatch.setitem(sys.modules, "pyatspi", None)
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    assert m.main(
        [str(tmp_path / "t.json"), "--timeout", "0.1", "--require-controls"]
    ) == 1


def test_the_role_listing_is_printed_once(tmp_path, monkeypatch, capsys):
    flags = ("--require-names", "--require-fields", "--require-controls")
    # With and without a missing name, which has its own listing.
    for widgets in ([HEADER], [HEADER, CONTINUE, BACK]):
        assert run_once(load(), monkeypatch, tmp_path, widgets, *flags) == 1
        assert capsys.readouterr().out.count("Names in the tree") == 1


def test_the_required_checkboxes_and_rows_are_in_the_capture():
    """texts.json is the text of each page, written by the capture mode."""
    m = load()
    texts = json.loads((SRC.parent / "docs/screenshots/texts.json").read_text())
    shown = " ".join(json.dumps(texts, ensure_ascii=False).split())
    for name in (*m.CHECK_BOXES, *(row for rows in m.PICK_ROWS for row in rows)):
        assert name in shown, name


def test_the_sample_pause_fits_the_page_hold_of_the_capture_mode():
    """A pause and the slowest tree read must fit in the time a page is shown."""
    slowest_read = 0.54  # seconds, measured in the screenshot job
    source_text = (SRC / "capture.rs").read_text()
    hold = re.search(r"^const SETTLE_MS: u64 = (\d+);", source_text, re.MULTILINE)
    assert hold, "capture.rs has no SETTLE_MS: point this test at the new page hold"
    assert load().SAMPLE_PAUSE + slowest_read < int(hold[1]) / 1000


@pytest.mark.parametrize("flag", ["--require-page-titles", "--require-fields", "--require-controls"])
def test_the_screenshot_job_requires_the_titles_the_fields_and_the_controls(flag):
    workflow = SCRIPT.parents[3] / ".github/workflows/screenshots-cosmic.yml"
    commands = [
        line for line in workflow.read_text().splitlines()
        if "tests/atspi-dump.py" in line
    ]
    assert commands and all(flag in line for line in commands)
