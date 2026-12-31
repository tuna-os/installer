#!/usr/bin/env python3
"""A picture of the window of every page on an X server: window-pictures.py BINARY DIR.

For a release build, which has no --snap. The X server must have nothing else on it
(xvfb-run), because a picture
is all of the screen that is not black, and must not reset when a window closes (-noreset).
"""
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

from PIL import ImageGrab

# How long a window may take to draw, and then to stop changing (a spinner never does).
DRAW, STILL = 60, 10


def screen():
    return ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).convert("RGB")


def drawn(picture):
    """The window on the screen, or None while it has not drawn its page."""
    box = picture.getbbox()
    if not box:
        return None
    window = picture.crop(box)
    # getcolors gives None when there are more: fewer than 40 is a blank window.
    return None if window.getcolors(39) else window


def wait_for_page(app):
    deadline = time.monotonic() + DRAW
    last = None
    while time.monotonic() < deadline:
        time.sleep(1)
        if app.poll() is not None:
            sys.exit(f"FAIL: the installer stopped with exit code {app.returncode}")
        window = drawn(screen())
        if not window:
            continue
        if last is None:
            deadline = time.monotonic() + STILL
        elif window.size == last.size and window.tobytes() == last.tobytes():
            return window
        last = window
    if last is None:
        sys.exit(f"FAIL: no window after {DRAW} seconds")
    return last


def wait_for_empty_screen():
    deadline = time.monotonic() + DRAW
    while screen().getbbox():
        if time.monotonic() > deadline:
            sys.exit("FAIL: the window of the last page does not close")
        time.sleep(0.5)


def main():
    binary = Path(sys.argv[1]).resolve()
    out = Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    pages = subprocess.run([binary, "--list-pages"], check=True,
                           capture_output=True, text=True).stdout.split()
    for number, page in enumerate(pages, 1):
        wait_for_empty_screen()
        app = subprocess.Popen([binary, "--page", page], start_new_session=True)
        try:
            wait_for_page(app).save(out / f"{number:02}-{page}.png")
            print(f"pictured {page}")
        finally:
            # All of the group: `flatpak run` has children.
            try:
                os.killpg(app.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            app.wait()


if __name__ == "__main__":
    main()
