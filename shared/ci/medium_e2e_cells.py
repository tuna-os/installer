#!/usr/bin/env python3
"""Which tunaOS medium cells medium-e2e.yml runs, and with which fishermand.

medium-e2e.yml calls tuna-os/tunaOS's image-installer.yml with
`installer_ref` = the commit under test. The tunaOS job then builds the
cell's native frontend from that commit (not from the medium's pin.env)
and, with `installer_daemon`, fishermand too. This script picks one cell per
affected desktop from the paths a pull request changed:

    kde, cosmic, niri, xfce  bonito:<desktop>, when the frontend's Flatpak
                             inputs changed (the filter of
                             flatpak-frontends.yml, plus this workflow)
    daemon                   true when fisherman changed (the gitlink today,
                             fisherman/ after #495): every native cell then
                             tests the new fishermand
    gnome                    bonito:gnome, with the daemon only: the
                             medium's GNOME frontend is gnome-setup, which
                             talks to fishermand and is not built here

A run that is not a pull request (the nightly, a dispatch) takes all four
native cells. It builds fishermand from the commit only when fisherman is
in the tree (`--fisherman-in-tree`). While it is a gitlink to the archived
tuna-os/fisherman, the medium's pinned daemon is newer than the gitlink,
and the nightly tests the frontends against the pin.

    git diff --name-only BASE HEAD | python3 shared/ci/medium_e2e_cells.py \\
        --event pull_request --github-output "$GITHUB_OUTPUT"
"""

from __future__ import annotations

import argparse
import re
import sys

NATIVE = ("kde", "cosmic", "niri", "xfce")
FISHERMAN = re.compile(r"^fisherman(/|$)")
COMMON = (
    r"shared/(account|branding|recipe|flatpak)/",
    r"fisherman(/|$)",
    r"shared/ci/frontends\.json",
    r"shared/ci/medium_e2e_cells\.py",
    r"\.github/workflows/medium-e2e\.yml",
)
# XFCE ships the shared Python package and the dry-run transcript
# (flatpak-frontends.yml).
EXTRA = {"xfce": (r"shared/python/", r"shared/progress/dry-run-transcript\.ndjson")}


def pattern(desktop: str) -> re.Pattern:
    parts = (rf"frontends/{desktop}/", *COMMON, *EXTRA.get(desktop, ()))
    return re.compile("^(" + "|".join(parts) + ")")


def select(changed: list[str], *, event: str, fisherman_in_tree: bool) -> dict[str, bool]:
    if event != "pull_request":
        out = {d: True for d in NATIVE}
        out["daemon"] = fisherman_in_tree
    else:
        out = {d: any(pattern(d).match(p) for p in changed) for d in NATIVE}
        out["daemon"] = any(FISHERMAN.match(p) for p in changed)
    out["gnome"] = out["daemon"]
    return out


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--event", required=True)
    parser.add_argument("--fisherman-in-tree", action="store_true")
    parser.add_argument("--github-output")
    args = parser.parse_args(argv)
    changed = [line.strip() for line in sys.stdin if line.strip()] if args.event == "pull_request" else []
    out = select(changed, event=args.event, fisherman_in_tree=args.fisherman_in_tree)
    lines = [f"{k}={'true' if v else 'false'}" for k, v in out.items()]
    print("\n".join(lines))
    if args.github_output:
        with open(args.github_output, "a", encoding="utf-8") as fh:
            fh.write("\n".join(lines) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
