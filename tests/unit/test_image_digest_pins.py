"""The required CI workflow checks registry image references for digest pins."""

import re
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
WORKFLOW = REPO / ".github" / "workflows" / "python-test.yml"


def test_python_tests_fetch_and_run_pinned_image_digest_checker():
    workflow = WORKFLOW.read_text(encoding="utf-8")
    match = re.search(
        r"      - name: Check registry image digest pins\n"
        r"        run: \|\n(?P<run>(?:          .*\n)+)",
        workflow,
    )
    assert match
    run = match.group("run")

    assert re.search(
        r"https://raw\.githubusercontent\.com/tuna-os/\.github/[0-9a-f]{40}/"
        r"scripts/check-image-digest-pins\.py",
        run,
    )
    assert "python3 check-image-digest-pins.py --extra shared/ci/frontends.json" in run


def test_fedora_digest_pins_use_the_registry_that_keeps_old_digests():
    """quay.io deletes the previous fedora digest at each daily rebuild, so a
    digest pinned there stops pulling within a day. registry.fedoraproject.org
    serves the same images and keeps the superseded digests."""
    workflows = sorted((REPO / ".github" / "workflows").glob("*.yml"))
    text = {path.name: path.read_text(encoding="utf-8") for path in workflows}

    on_quay = [name for name, body in text.items() if re.search(r"quay\.io/fedora/fedora:\S+@sha256:", body)]
    assert on_quay == []
    assert any("registry.fedoraproject.org/fedora:45@sha256:" in body for body in text.values())
