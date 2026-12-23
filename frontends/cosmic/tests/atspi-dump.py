#!/usr/bin/env python3
"""Dump the installer's AT-SPI tree and check it against DESIGN.md.

Run as `python3 -I tests/atspi-dump.py OUT.json [--watch] [--app NAME]
[--timeout SECONDS] [--require-child] [--require-names]
[--require-page-titles] [--require-fields] [--require-controls]`. Needs
pyatspi (python3-pyatspi) and a running AT-SPI bus.

It finds the application in the AT-SPI registry, writes its whole tree
(role, name, states, children) as JSON, then checks the names listed in
DESIGN.md, "Names for the screen-reader and the shared harness":

  * a header text `Step {n} of {total} · {title}`
  * buttons named `Continue` and `Back`

With --watch it keeps sampling until the application leaves the registry and
writes OUT-01.json, OUT-02.json ... one per distinct tree (the capture mode
steps through the pages by itself). The check then reads every dump: a name
counts as found if any page has it.

It prints the report and appends it to $GITHUB_STEP_SUMMARY: every distinct
header, the buttons, and what is missing. When a name is missing it also lists
the `role: name` pairs that are in the trees, so the log alone shows whether a
name is absent or has another role. By default this is only a report and exits
0, except for a usage error. Five flags make it a gate: --require-child exits
1 when no widget node was dumped, --require-names exits 1 when any of the
names above is missing from every dump, --require-page-titles exits 1 when
a page of the capture has no step header in any dump, and lists those pages,
--require-fields exits 1 when a text field of the account page is missing
from every dump, and lists those fields, and --require-controls exits 1 when
no dump has the file system dropdown, the encryption dropdown, a progress bar
with a name, one of the two checkboxes that hold the install, or the chosen
row and another row of one of the pick lists, and lists what is missing. A
label with the text of the field or the control does not count: the node needs
the role. A checkbox and a row also need their state: checkable, and for a row
checked only when it is the chosen one.
The pages and their titles are read from src/main.rs and src/ui.rs.
"""
import argparse
import hashlib
import json
import os
import pathlib
import re
import sys
import time

HEADER = re.compile(r"^Step \d+ of \d+ · (\S.*)")
BUTTONS = ("Continue", "Back")
BUTTON_ROLES = ("push button", "button")
# The text fields of the account page (src/ui.rs), and the roles they can have.
FIELDS = ("Username", "Full name", "Password", "Confirm password", "Computer name")
FIELD_ROLES = ("entry", "text", "password text")
# The dropdowns of the file system and encryption pages (src/ui.rs). The radio
# and the switch are not checked: the capture may not show them.
COMBO_BOXES = ("Filesystem", "Disk encryption")
COMBO_BOX_ROLES = ("combo box",)
PROGRESS_BAR_ROLES = ("progress bar",)
# The checkboxes of the terms and recovery key pages. Neither is checked in the
# capture.
CHECK_BOXES = (
    "I have read and accept the Terms of Use",
    "I have saved my recovery key",
)
CHECK_BOX_ROLES = ("check box",)
# One (chosen row, other row) for each pick list: image, language, keyboard,
# time zone, disk, install mode. The rows are what src/capture.rs shows. The
# Rust tests in src/ui.rs check every row.
PICK_ROWS = (
    ("Capture Desktop \u203a Stable", "Capture Desktop \u203a Beta"),
    ("Deutsch (DE)", "English (US)"),
    ("German (de)", "French (fr)"),
    ("Berlin (Europe)", "Paris (Europe)"),
    ("Samsung SSD 870 EVO 500GB", "Extreme SSD"),
    ("Install to Free Space", "Use Entire Disk"),
)
PICK_ROW_ROLES = ("radio button",)
DEFAULT_APP = "tuna-installer-cosmic"
SRC = pathlib.Path(__file__).resolve().parents[1] / "src"
# Pages that show no step header by design: `Page` variant -> the reason.
# header_start (src/main.rs) draws the header on every page, so none today.
PAGES_WITHOUT_HEADER = {}
# Seconds between two samples. The capture mode holds a page for 0.7 s
# (SETTLE_MS in src/capture.rs) and reading one tree took up to 0.54 s, so
# the two together must stay below 0.7 s or a page is skipped.
# The wait for the application to appear uses the same pause, and the unit test
# checks it against SETTLE_MS.
SAMPLE_PAUSE = 0.05
# Limits of the `role: name` list in the report.
MAX_NAMES = 60
MAX_NAME_LENGTH = 120


def walk(node, depth=0):
    """Every node of a dumped tree, depth first."""
    yield node
    for child in node.get("children", []):
        yield from walk(child, depth + 1)


def check(trees):
    """Names found and missing across the dumped trees."""
    nodes = [n for t in trees for n in walk(t)]
    texts = [n.get("name", "") for n in nodes] + [n.get("text", "") for n in nodes]
    found = {"header": sorted({t for t in texts if HEADER.match(t or "")})}
    for label in BUTTONS:
        found[label] = [
            n
            for n in nodes
            if n.get("name") == label and n.get("role") in BUTTON_ROLES
        ] and [label]
    missing = []
    if not found["header"]:
        missing.append("header 'Step {n} of {total} · {title}'")
    missing += [f"button {b}" for b in BUTTONS if not found[b]]
    return found, missing


def missing_fields(trees):
    """The FIELDS that no dumped tree has as a text field node."""
    shown = {
        n.get("name") for t in trees for n in walk(t) if n.get("role") in FIELD_ROLES
    }
    return [f for f in FIELDS if f not in shown]


def missing_controls(trees):
    """The controls that no dumped tree has, or has without their state."""
    names = {COMBO_BOX_ROLES: set(), PROGRESS_BAR_ROLES: set()}
    for node in (n for t in trees for n in walk(t)):
        for roles, found in names.items():
            if node.get("role") in roles:
                found.add((node.get("name") or "").strip())
    missing = [f"combo box {c}" for c in COMBO_BOXES if c not in names[COMBO_BOX_ROLES]]
    if not any(names[PROGRESS_BAR_ROLES]):
        missing.append("progress bar with a name")
    nodes = [n for t in trees for n in walk(t)]
    toggles = [(CHECK_BOX_ROLES, name, False) for name in CHECK_BOXES]
    for chosen, other in PICK_ROWS:
        toggles += [(PICK_ROW_ROLES, chosen, True), (PICK_ROW_ROLES, other, False)]
    for roles, name, checked in toggles:
        problem = toggle_problem(nodes, roles, name, checked)
        if problem is not None:
            missing.append(f"{roles[0]} {name}{problem}")
    return missing


def toggle_problem(nodes, roles, name, checked):
    """None when a node is as wanted, else what to add to its name."""
    found = [
        n.get("states", [])
        for n in nodes
        if n.get("role") in roles and n.get("name") == name
    ]
    if any("checkable" in s and ("checked" in s) == checked for s in found):
        return None
    if not found:
        return ""
    if not any("checkable" in s for s in found):
        return " (not checkable)"
    return " (not checked)" if checked else " (checked)"


def expected_titles(src=SRC, without_header=PAGES_WITHOUT_HEADER):
    """{page: title} of the pages the capture mode steps through.

    The pages are `Page::ORDER`, which src/capture.rs walks; the titles are
    the `ui::copy` constants that `Page::title` returns. A source that does
    not parse is an error: a page lost here would never be checked.
    """
    main_rs = re.sub(r"//.*", "", (src / "main.rs").read_text(encoding="utf-8"))
    ui_rs = (src / "ui.rs").read_text(encoding="utf-8")
    order = re.search(r"const ORDER: \[Page; (\d+)\] = \[(.*?)\];", main_rs, re.S)
    page_impl = re.search(r"^impl Page \{(.*?)^\}", main_rs, re.S | re.M)
    title_fn = page_impl and re.search(r"fn title\(.*?^    \}", page_impl[1], re.S | re.M)
    if not order or not title_fn:
        raise ValueError("src/main.rs: Page::ORDER or Page::title not found")
    pages = re.findall(r"Page::(\w+)", order[2])
    if len(pages) != int(order[1]):
        raise ValueError(f"Page::ORDER: read {len(pages)} of {order[1]} pages")
    unknown = sorted(set(without_header) - set(pages))
    if unknown:
        raise ValueError(f"PAGES_WITHOUT_HEADER: no such page: {', '.join(unknown)}")
    constants = dict(re.findall(r"Page::(\w+)\s*=>\s*copy::(\w+)", title_fn[0]))
    titles = {}
    for page in pages:
        if page in without_header:
            continue
        name = constants.get(page)
        literal = name and re.search(
            rf'const {name}: &str\s*=\s*"((?:[^"\\]|\\.)*)";', ui_rs
        )
        if not literal:
            raise ValueError(f"no title found for Page::{page}")
        # Rust's \u{b7}, then the escapes that JSON shares with Rust.
        text = re.sub(
            r"\\u\{(\w+)\}", lambda m: chr(int(m[1], 16)), literal[1]
        )
        titles[page] = json.loads(f'"{text}"')
    return titles


def missing_titles(expected, headers):
    """The expected {page: title} that no step header shows."""
    shown = {HEADER.match(h)[1] for h in headers}
    return {page: title for page, title in expected.items() if title not in shown}


def titles_summary(expected, missing):
    lost = ", ".join(f"{page} (`{title}`)" for page, title in missing.items())
    return "\n".join([
        f"- page titles: {len(expected) - len(missing)} of {len(expected)} in a step header",
        "",
        f"Pages without a step header: {lost or 'none'}",
        "",
    ])


def dump_node(acc, depth=0, limit=40):
    node = {"role": "", "name": "", "states": [], "children": []}
    try:
        # Read straight from the accessible, not through the cached list.
        node["childCount"] = acc.childCount
        node["role"] = acc.getRoleName()
        node["name"] = acc.name or ""
        node["states"] = sorted(
            s.value_nick if hasattr(s, "value_nick") else str(s)
            for s in acc.getState().getStates()
        )
        if depth < limit:
            for i in range(acc.childCount):
                child = acc.getChildAtIndex(i)
                if child is not None:
                    node["children"].append(dump_node(child, depth + 1, limit))
    except Exception as err:  # a node can vanish while we read it
        node["error"] = str(err)
    return node


def find_app(pyatspi, name):
    desktop = pyatspi.Registry.getDesktop(0)
    for i in range(desktop.childCount):
        try:
            app = desktop.getChildAtIndex(i)
        except Exception:
            continue
        if app is not None and name in (app.name or ""):
            return app
    return None


def frames(trees):
    """Frame/window nodes: the app's direct children."""
    return [c for t in trees for c in t.get("children", [])]


def widget_node_count(trees):
    """Count all nodes below the app's frame/window nodes."""
    return sum(
        sum(1 for _ in walk(frame)) - 1
        for frame in frames(trees)
    )


def tree_is_empty(trees):
    """True when there are frames and every one has zero children."""
    fr = frames(trees)
    return bool(fr) and all(
        not f.get("children") and not f.get("childCount") for f in fr
    )


def named_nodes(trees):
    """Sorted distinct `role: name` pairs of the nodes that have a name.

    Names that resemble a checked one come first, so that the cap on the list
    cannot hide them behind the other labels.
    """
    rows = [row for pair in PICK_ROWS for row in pair]
    near = ("Step ", *BUTTONS, *FIELDS, *COMBO_BOXES, *CHECK_BOXES, *rows)
    pairs = set()
    for node in (n for t in trees for n in walk(t)):
        name = " ".join((node.get("name") or "").split())
        if name:
            pair = f"{node.get('role', '')}: {name}"[:MAX_NAME_LENGTH]
            pairs.add((not any(n in name for n in near), pair))
    return [pair for _, pair in sorted(pairs)]


def names_listing(trees):
    """The lines of the capped `role: name` list."""
    names = named_nodes(trees)
    lines = ["", "Names in the tree (role: name):", ""]
    lines += [f"- `{n}`" for n in names[:MAX_NAMES]]
    if len(names) > MAX_NAMES:
        lines.append(f"- ... and {len(names) - MAX_NAMES} more")
    return lines


def fields_summary(lost, trees, listed):
    """The text field report. `listed`: summary() already has the names."""
    lines = [
        f"- text fields: {len(FIELDS) - len(lost)} of {len(FIELDS)} found",
        "",
        f"Missing text fields: {', '.join(lost) or 'none'}",
    ]
    if lost and trees and not listed:
        lines += names_listing(trees)
    return "\n".join([*lines, ""])


def controls_summary(lost, trees, listed):
    """The control report. `listed`: the report already has the names."""
    lines = [f"Missing controls: {', '.join(lost) or 'none'}"]
    if lost and trees and not listed:
        lines += names_listing(trees)
    return "\n".join([*lines, ""])


def summary(found, missing, files, error, trees=()):
    lines = ["### AT-SPI names (cosmic)", ""]
    if error:
        lines += [f"No tree was dumped: {error}", ""]
    else:
        lines += [f"Dumped {len(files)} tree(s).", ""]
        if tree_is_empty(trees):
            lines += [
                "tree is empty: accesskit registered the window but pushed "
                "no widget nodes",
                "",
            ]
        for f in frames(trees)[-1:]:
            lines += [
                f"- last frame: childCount={f.get('childCount')}, "
                f"cached children={len(f.get('children', []))}",
                "",
            ]
        lines.append(f"- non-window child nodes: {widget_node_count(trees)}")
        headers = found["header"]
        lines.append(
            f"- headers: {f'{len(headers)} found' if headers else 'MISSING'}"
        )
        lines += [f"  - `{h}`" for h in headers]
        for b in BUTTONS:
            lines.append(f"- button {b}: {'found' if found[b] else 'MISSING'}")
        lines.append("")
        lines.append(
            "Missing: " + (", ".join(missing) if missing else "nothing")
        )
        if missing and trees:
            lines += names_listing(trees)
    lines.append("")
    return "\n".join(lines)


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--app", default=DEFAULT_APP)
    ap.add_argument("--timeout", type=float, default=60.0)
    ap.add_argument("--watch", action="store_true")
    ap.add_argument(
        "--require-child",
        action="store_true",
        help="exit unsuccessfully if the tree has no non-window child nodes",
    )
    ap.add_argument(
        "--require-names",
        action="store_true",
        help="exit unsuccessfully if the step header, Continue or Back is missing",
    )
    ap.add_argument(
        "--require-page-titles",
        action="store_true",
        help="exit unsuccessfully if a page of the capture has no step header",
    )
    ap.add_argument(
        "--require-fields",
        action="store_true",
        help="exit unsuccessfully if a text field of the account page is missing",
    )
    ap.add_argument(
        "--require-controls",
        action="store_true",
        help="exit unsuccessfully if a dropdown, a checkbox, a pick row or every "
        "named progress bar is missing, or a checkbox or pick row has no state",
    )
    args = ap.parse_args(argv)
    expected = expected_titles() if args.require_page_titles else {}

    files, trees, error = [], [], ""
    try:
        import pyatspi
    except ImportError as err:
        pyatspi, error = None, f"pyatspi is not installed ({err})"

    if pyatspi:
        stem, ext = os.path.splitext(args.out)
        deadline = time.monotonic() + args.timeout
        seen, ever_seen = set(), False
        page_since, last_digest, final_digest = None, None, None
        final_path = f"{stem}-final{ext}"
        while time.monotonic() < deadline:
            app = find_app(pyatspi, args.app)
            if app is None:
                if ever_seen:
                    break
                time.sleep(SAMPLE_PAUSE)
                continue
            ever_seen = True
            now = time.monotonic()
            tree = dump_node(app)
            digest = hashlib.sha256(
                json.dumps(tree, sort_keys=True).encode()
            ).hexdigest()
            if digest != last_digest:
                page_since, last_digest = now, digest
                if digest not in seen:
                    seen.add(digest)
                    path = f"{stem}-{len(files) + 1:02d}{ext}" if args.watch else args.out
                    with open(path, "w") as fh:
                        json.dump(tree, fh, indent=1)
                    files.append(path)
                    trees.append(tree)
            elif args.watch and now - page_since >= 3.0 and final_digest != digest:
                # Final sample: the app has held this page for 3 s+, which
                # rules out a cache artifact or a timing race. The last
                # stable page wins; it is not one of the numbered trees.
                final_digest = digest
                with open(final_path, "w") as fh:
                    json.dump(tree, fh, indent=1)
            if not args.watch:
                break
            time.sleep(SAMPLE_PAUSE)
        if not trees:
            error = f"application '{args.app}' did not appear in the AT-SPI registry"

    found, missing = check(trees)
    text = summary(found, missing, files, error, trees)
    no_title = missing_titles(expected, found["header"])
    if args.require_page_titles:
        text += "\n" + titles_summary(expected, no_title)
    no_field = missing_fields(trees) if args.require_fields else []
    if args.require_fields:
        text += "\n" + fields_summary(no_field, trees, listed=bool(missing))
    no_control = missing_controls(trees) if args.require_controls else []
    if args.require_controls:
        text += "\n" + controls_summary(
            no_control, trees, listed=bool(missing or no_field)
        )
    print(text)
    target = os.environ.get("GITHUB_STEP_SUMMARY")
    if target:
        with open(target, "a") as fh:
            fh.write(text + "\n")
    no_child = args.require_child and widget_node_count(trees) == 0
    no_names = args.require_names and bool(missing)
    return int(
        no_child
        or no_names
        or bool(no_title)
        or bool(no_field)
        or bool(no_control)
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
