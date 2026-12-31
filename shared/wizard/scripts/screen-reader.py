#!/usr/bin/env python3
"""Checks what a screen reader gets of each page.

    xvfb-run -a dbus-run-session -- python3 scripts/screen-reader.py BINARY [OUT_DIR]

It opens each page in a real window, reads its AT-SPI tree and fails when the
window isn't there, when a control has no name, when a page or dialog has no heading, or
when a field that the user must fill in isn't there as one that takes text.
With OUT_DIR it also writes the trees there as JSON. It needs pyatspi.
"""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

import pyatspi

REPO = Path(__file__).resolve().parents[3]
# Page -> the fields on it, by name. The other pages have none.
FIELDS = {
    "passphrase": ["Passphrase", "Confirm passphrase"],
    "account": ["Full name", "Username", "Password", "Confirm password", "Computer name"],
}
CONTROLS = {
    "push button", "button", "toggle button", "check box", "radio button", "switch",
    "entry", "text", "password text", "combo box", "progress bar", "slider", "page tab",
}
HEADINGS = {"heading", "dialog", "alert"}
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
    # The name of a dialog is its heading, and hides that of the page.
    if not any(n["role"] in HEADINGS and n["name"].strip() for n in nodes):
        found.append("no heading")
    texts = {n["name"] for n in nodes if n["role"] in TEXT}
    found += [f"no field {name!r}" for name in fields if name not in texts]
    return found


def main():
    binary = Path(sys.argv[1]).resolve()
    out = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    start_bus()
    bad = 0
    env = os.environ | {
        "BOOTC_INSTALLER_BRANDING": str(REPO / "shared/walkthrough/capture-branding.json"),
        "BOOTC_INSTALLER_PRODUCT_NAME": "Example OS",
        "LANG": "C.UTF-8",
    }
    pages = subprocess.run([binary, "--list-pages"], check=True, capture_output=True, text=True)
    for page in pages.stdout.split():
        fields = FIELDS.get(page, [])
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
