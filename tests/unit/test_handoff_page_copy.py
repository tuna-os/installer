"""The QML handoff pages (KDE, Niri) pick their copy by the wire modes.

The wire spells the soft reboot `soft_reboot`. A page that compares against
`soft-reboot` would show the full-reboot copy for it, silently. The cases are
the shared ones every frontend's probe parser meets; here the page sources
must have a branch for each mode, on the wire spelling.
"""
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CASES = json.loads((ROOT / "shared/probe/handoff-cases.json").read_text())["cases"]
PAGES = {
    "kde": ROOT / "frontends/kde/modules/handoff/contents/ui/main.qml",
    "niri": ROOT / "frontends/niri/ui/installer.qml",
}


def test_wire_modes_are_the_ones_the_idl_names():
    modes = {c["mode"] for c in CASES}
    assert modes == {"migrate", "soft_reboot", "reboot"}
    assert all("-" not in c["mode"] for c in CASES)


def test_qml_handoff_pages_branch_on_every_wire_mode():
    for name, path in PAGES.items():
        src = path.read_text()
        assert not re.search(r'[=!]==\s*"soft-reboot"', src), name
        assert re.search(r'[Mm]ode\s*===\s*"migrate"', src), name
        assert re.search(r'[Mm]ode\s*===\s*"soft_reboot"', src), name
