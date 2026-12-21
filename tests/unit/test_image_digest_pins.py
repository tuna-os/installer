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
