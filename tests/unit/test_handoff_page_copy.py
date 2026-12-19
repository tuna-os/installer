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


def test_gnome_has_no_handoff_consumer():
    """GNOME has no handoff page today.

    No file under bootc_installer/ may spell a handoff mode or read the Probe
    `handoff` field. A GNOME handoff parser must first be added to the shared
    cases in shared/probe/handoff-cases.json, then tested against them.
    """
    pattern = re.compile(
        r"soft_reboot|soft-reboot|\[\s*[\"']handoff[\"']\s*\]|\.get\(\s*[\"']handoff[\"']|\.handoff\b"
    )
    hits = []
    for path in (ROOT / "bootc_installer").rglob("*.py"):
        for n, line in enumerate(path.read_text(errors="replace").splitlines(), 1):
            if pattern.search(line):
                hits.append(f"{path.relative_to(ROOT)}:{n}")
    assert not hits, hits
