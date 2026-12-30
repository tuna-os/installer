#!/usr/bin/env python3
"""Checks what a screen reader gets of each page.

    xvfb-run -a dbus-run-session -- python3 scripts/screen-reader.py BINARY [OUT_DIR]

It opens each page in a real window, reads its AT-SPI tree and fails when the
window isn't there, when a control has no name, when a page has no heading, or
when a field that the user must fill in isn't there as one that takes text.
With OUT_DIR it also writes the trees there as JSON. It needs pyatspi.
"""
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import pyatspi

REPO = Path(__file__).resolve().parents[2]
# Page -> the fields on it, by name. Only what is in view has a node, so the
# hostname at the end of the disk page is not listed.
PAGES = {
    "welcome": [],
    "language": [],
    "keyboard": [],
    "timezone": [],
    "image": [],
    "qr-companion": [],
    "disk": [],
    "encryption": ["Password", "Confirm Password"],
    "user": ["Name", "Username", "Password", "Confirm Password"],
    "confirm": ["Hostname"],
    "progress": [],
    "recovery-key": [],
    "done": [],
    "requirements-ram": [],
    "requirements-cpu": [],
    "requirements-uefi": [],
}
CONTROLS = {
    "push button", "button", "toggle button", "check box", "radio button", "switch",
    "entry", "text", "password text", "combo box", "progress bar", "slider", "page tab",
}
TEXT = {"entry", "text", "password text"}
WAIT = 15


def start_bus():
    """Starts the bus of the screen readers, and says that one is listening."""
    subprocess.Popen(["/usr/libexec/at-spi-bus-launcher", "--launch-immediately"])
    ask = ["dbus-send", "--session", "--dest=org.a11y.Bus", "--type=method_call",
           "--print-reply", "/org/a11y/bus", "org.freedesktop.DBus.Properties.Set",
           "string:org.a11y.Status", "string:ScreenReaderEnabled", "variant:boolean:true"]
    for _ in range(40):
        if subprocess.run(ask, capture_output=True).returncode == 0:
            # An app that comes before the registry isn't in it.
            list(pyatspi.Registry.getDesktop(0))
            time.sleep(1)
            return
        time.sleep(0.25)
    sys.exit("FAIL: there is no AT-SPI bus")


def read(node, depth=0):
    states = [pyatspi.stateToString(s) for s in node.getState().getStates()]
    children = [node.getChildAtIndex(i) for i in range(node.childCount)] if depth < 60 else []
    return {
        "role": node.getRoleName(),
        "name": node.name or "",
        "states": sorted(states),
        "children": [read(c, depth + 1) for c in children if c is not None],
    }


def walk(tree):
    yield tree
    for child in tree["children"]:
        yield from walk(child)


def tree_of(process):
    """The tree of the app, once it has more than a window in it."""
    last = None
    until = time.monotonic() + WAIT
    while time.monotonic() < until and process.poll() is None:
        for app in pyatspi.Registry.getDesktop(0):
            try:
                if app is not None and app.get_process_id() == process.pid:
                    tree = read(app)
                    # The same twice: nothing is on its way any more.
                    if tree == last and sum(1 for _ in walk(tree)) > 4:
                        return tree
                    last = tree
            except Exception as error:  # A node can go while it is read.
                last = None
                print(f"  reading again: {error}")
        time.sleep(0.2)
    return last


def problems(tree, fields):
    if tree is None:
        return ["the window isn't on the AT-SPI bus"]
    nodes = list(walk(tree))
    found = [f"a {n['role']} without a name" for n in nodes
             if n["role"] in CONTROLS and not n["name"].strip()]
    if not any(n["role"] == "heading" and n["name"].strip() for n in nodes):
        found.append("no heading")
    texts = {n["name"] for n in nodes if n["role"] in TEXT}
    found += [f"no field {name!r}" for name in fields if name not in texts]
    return found


def main():
    binary = Path(sys.argv[1]).resolve()
    out = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    start_bus()
    bad = 0
    with tempfile.TemporaryDirectory() as work:
        probe = json.loads((REPO / "shared/probe/fixtures/laptop.json").read_text())
        probe["live"] = {"is_live": False, "live_image": ""}
        Path(work, "probe.json").write_text(json.dumps(probe))
        env = os.environ | {
            "BOOTC_DEMO": "1",
            "BOOTC_CUSTOM_RECIPE": str(REPO / "recipe.json"),
            "BOOTC_INSTALLER_PRODUCT_NAME": "Example OS",
            "BOOTC_INSTALLER_FAKE_PROBE": str(Path(work, "probe.json")),
            "FISHERMAN_IMAGES_PATH": str(REPO / "shared/walkthrough/capture-catalog.json"),
            "LANG": "C.UTF-8",
        }
        for page, fields in PAGES.items():
            app = subprocess.Popen([binary, "--page", page], env=env, stderr=subprocess.DEVNULL)
            try:
                tree = tree_of(app)
            finally:
                app.terminate()
                app.wait()
            found = problems(tree, fields)
            bad += bool(found)
            print(f"{page}: {'; '.join(found) or 'ok'}")
            if out is not None and tree is not None:
                out.mkdir(parents=True, exist_ok=True)
                (out / f"{page}.json").write_text(json.dumps(tree, indent=1, ensure_ascii=False))
    sys.exit(f"FAIL: {bad} pages" if bad else 0)


if __name__ == "__main__":
    main()
