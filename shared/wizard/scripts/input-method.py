#!/usr/bin/env python3
"""Types Japanese into the name fields with a real input method.

    xvfb-run -a dbus-run-session -- python3 scripts/input-method.py BINARY [OUT_DIR]

It starts Fcitx 5 with Anthy and opens the account page in a real window, which
reaches the input method over XIM. In each name field it types romaji as X key
events, converts, accepts with Enter, and cancels a second composition with
Escape, reading the field over AT-SPI. A plain GTK 3 entry gets the same keys
over XIM first: what it receives is what the installer must receive, and a
failure there is one of this script or of the session, not of the installer.
With OUT_DIR it keeps pictures taken during each composition, and the log of
Fcitx 5. It needs what screen-reader.py needs, fcitx5, fcitx5-anthy, xdotool,
PyGObject with GTK 3, and Pillow.
Anthy keeps what was chosen in the home that passwd names, whatever HOME says.

It does not cover Wayland (text-input-v3) or IBus.
"""
import importlib.util
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import pyatspi
from PIL import ImageGrab

HERE = Path(__file__).resolve()
FIELDS = ["Full name", "Username", "Computer name"]
ROMAJI, KANA = "nihongo", "にほんご"
SECOND_ROMAJI, SECOND_KANA = "sakura", "さくら"
WAIT = 15

spec = importlib.util.spec_from_file_location("screen_reader", HERE.with_name("screen-reader.py"))
screen_reader = importlib.util.module_from_spec(spec)
spec.loader.exec_module(screen_reader)


def control():
    """A window with one GTK 3 entry per field, and nothing else."""
    import gi

    gi.require_version("Gtk", "3.0")
    from gi.repository import Gtk

    window = Gtk.Window()
    window.set_default_size(400, 200)
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
    for name in FIELDS:
        entry = Gtk.Entry()
        entry.get_accessible().set_name(name)
        box.add(entry)
    window.add(box)
    window.connect("destroy", Gtk.main_quit)
    window.show_all()
    Gtk.main()


def wait_for(read, wanted):
    """Reads until it gets `wanted` or time runs out, and returns the last reading."""
    until = time.monotonic() + WAIT
    while True:
        got = read()
        if got == wanted or time.monotonic() > until:
            return got
        time.sleep(0.2)


def xdotool(*args):
    done = subprocess.run(["xdotool", *args], check=True, capture_output=True,
                          text=True, timeout=WAIT)
    return done.stdout


def key(*keys):
    xdotool("key", "--delay", "200", *keys)
    time.sleep(0.5)


def type_romaji(text):
    xdotool("type", "--delay", "150", text)


def find(process, name):
    """The text field of this name in the app, or None."""
    for app in pyatspi.Registry.getDesktop(0):
        try:
            if app is None or app.get_process_id() != process.pid:
                continue
            nodes = [app]
            while nodes:
                node = nodes.pop()
                if node.name == name and node.getRoleName() in screen_reader.TEXT:
                    return node
                nodes += [child for child in node if child is not None]
        except Exception as error:  # A node can go while it is read.
            print(f"  reading again: {error}")
    return None


def value(process, name):
    """What the field holds, or None when it is not on the screen."""
    node = find(process, name)
    try:
        return None if node is None else node.queryText().getText(0, -1)
    except Exception:
        return None


def picture(out, name):
    if out is not None:
        screen = ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
        screen.crop(screen.getbbox()).save(out / f"{name}.png")


def compose_in(process, window, name, out, label):
    """Composes twice in one field. Returns what the field held after each step."""
    node = find(process, name)
    if node is None:
        return {"field": None}
    at = node.queryComponent().getExtents(pyatspi.WINDOW_COORDS)
    xdotool("mousemove", "--window", window, str(at.x + at.width // 2), str(at.y + at.height // 2))
    xdotool("click", "1")
    time.sleep(0.5)
    key("ctrl+a", "BackSpace")

    def read():
        return value(process, name)

    seen = {"field": wait_for(read, "")}
    type_romaji(ROMAJI)
    # GTK does not give AT-SPI the text that is still being composed.
    seen["composing"] = wait_for(read, KANA) if label != "control" else None
    time.sleep(0.5)
    picture(out, f"{label}-{name}-1-composing")
    key("space")
    picture(out, f"{label}-{name}-2-converted")
    key("Return")
    time.sleep(1)
    seen["accepted"] = read()

    type_romaji(SECOND_ROMAJI)
    time.sleep(1)
    seen["second"] = read()
    # A second Space opens the candidate list. Escape first goes back from it,
    # then drops the composition. Nothing is committed, so Anthy learns nothing.
    key("space", "space")
    picture(out, f"{label}-{name}-3-candidates")
    key("Escape", "Escape")
    time.sleep(1)
    seen["cancelled"] = read()
    return seen


def checks(seen, japanese):
    """(check, what the field held, what it had to hold). None: the page was left."""
    before = seen.get("accepted")
    return [
        ("composing", seen.get("composing"), KANA),
        ("accepted", before, japanese),
        ("second", seen.get("second"), None if before is None else before + SECOND_KANA),
        ("cancelled", seen.get("cancelled"), japanese),
    ]


def run(command, env, out, label):
    process = subprocess.Popen(command, env=env, stderr=subprocess.DEVNULL)
    try:
        if screen_reader.tree_of(process) is None:
            sys.exit(f"FAIL: {label}: the window isn't on the AT-SPI bus")
        window = xdotool("search", "--sync", "--onlyvisible", "--pid", str(process.pid)).split()[-1]
        xdotool("windowfocus", "--sync", window)
        return {name: compose_in(process, window, name, out, label) for name in FIELDS}
    finally:
        process.terminate()
        process.wait(timeout=WAIT)


def start_input_method(home, log):
    """Fcitx 5 with Anthy on, drawing the composition in the field of the app."""
    config = home / "fcitx5"
    (config / "conf").mkdir(parents=True)
    (config / "profile").write_text(
        "[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=anthy\n"
        "[Groups/0/Items/0]\nName=keyboard-us\n[Groups/0/Items/1]\nName=anthy\n"
        "[GroupOrder]\n0=Default\n"
    )
    (config / "config").write_text("[Behavior]\nActiveByDefault=True\nShareInputState=All\n")
    # Off by default: Fcitx then draws the text being composed in a box of its own.
    (config / "conf/xim.conf").write_text("UseOnTheSpot=True\n")
    process = subprocess.Popen(
        ["fcitx5", "--disable=wayland,waylandim"],
        env=os.environ | {"XDG_CONFIG_HOME": str(home), "XDG_DATA_HOME": str(home / "data")},
        stdout=log, stderr=subprocess.STDOUT,
    )

    def owned():
        if process.poll() is not None:
            sys.exit("FAIL: Fcitx 5 exited while it started")
        done = subprocess.run(
            ["dbus-send", "--session", "--print-reply", "--dest=org.freedesktop.DBus",
             "/org/freedesktop/DBus", "org.freedesktop.DBus.NameHasOwner",
             "string:org.fcitx.Fcitx5"],
            capture_output=True, text=True, timeout=WAIT)
        return "boolean true" in done.stdout

    def current():
        done = subprocess.run(["fcitx5-remote", "-n"], capture_output=True, text=True, timeout=WAIT)
        return done.stdout.strip()

    # fcitx5-remote makes D-Bus start a second Fcitx 5, without this config, when
    # the name has no owner yet. So wait for this one to take it first.
    if not wait_for(owned, True) or wait_for(current, "anthy") != "anthy":
        process.kill()
        sys.exit("FAIL: Fcitx 5 did not start with Anthy")
    time.sleep(2)  # Its XIM server comes up beside its D-Bus name.
    return process


def main():
    if sys.argv[1] == "--control":
        return control()
    binary = Path(sys.argv[1]).resolve()
    out = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    if out is not None:
        out.mkdir(parents=True, exist_ok=True)
    screen_reader.start_bus()
    env = os.environ | {
        "BOOTC_INSTALLER_BRANDING": str(screen_reader.REPO / "shared/walkthrough/capture-branding.json"),
        "BOOTC_INSTALLER_PRODUCT_NAME": "Example OS",
        "LANG": "en_US.UTF-8",
        "XMODIFIERS": "@im=fcitx",
    }
    env.pop("LC_ALL", None)
    with tempfile.TemporaryDirectory() as home, \
            open((out / "fcitx5.log") if out else os.devnull, "w") as log:
        input_method = start_input_method(Path(home), log)
        try:
            entries = run([sys.executable, str(HERE), "--control"],
                          env | {"GTK_IM_MODULE": "xim", "GDK_BACKEND": "x11"}, out, "control")
            japanese = entries[FIELDS[0]].get("accepted")
            if not japanese or japanese.isascii():
                sys.exit(f"FAIL: control: no Japanese in a GTK entry: {entries}")
            for name, seen in entries.items():
                if (seen.get("accepted"), seen.get("cancelled")) != (japanese, japanese):
                    sys.exit(f"FAIL: control, {name}: {seen}")
            print(f"control: ok, a GTK entry gets {japanese}")
            fields = run([binary, "--page", "account"], env, out, binary.name)
        finally:
            input_method.terminate()
            input_method.wait(timeout=WAIT)

    bad = 0
    for name, seen in fields.items():
        for check, got, wanted in checks(seen, japanese):
            failed = got is None or got != wanted
            bad += failed
            print(f"{name}, {check}: {got!r}, wanted {wanted!r}: {'FAIL' if failed else 'ok'}")
    sys.exit(f"FAIL: {bad} checks" if bad else 0)


if __name__ == "__main__":
    main()
