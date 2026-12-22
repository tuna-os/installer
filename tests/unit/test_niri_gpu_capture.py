"""How screenshots-niri-gpu.yml starts its container, and what a failed run leaves.

The tuna-iso-gpu runner is a pod with nested podman and no Docker daemon, so
the job cannot use a job-level `container:`; a step calls `podman run`. The
capture needs a GPU, so these tests hold only the parts that need none.
"""

import os
import re
import subprocess
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
WORKFLOW = REPO / ".github" / "workflows" / "screenshots-niri-gpu.yml"
GPU = REPO / "frontends" / "niri" / "tests" / "gpu"


def test_the_job_starts_its_container_with_podman():
    job = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))["jobs"]["capture"]
    assert job["runs-on"] == "tuna-iso-gpu"
    assert "container" not in job

    runs = [step["run"] for step in job["steps"] if "podman run" in step.get("run", "")]
    assert len(runs) == 1
    assert "--device /dev/dri/renderD128" in runs[0]
    assert "--privileged" not in runs[0]
    assert re.search(r"registry\.fedoraproject\.org/fedora:\d+@sha256:[0-9a-f]{64}", runs[0])
    assert "bash frontends/niri/tests/gpu/ci.sh" in runs[0]


def test_the_scripts_parse_and_are_executable():
    for name in ("ci.sh", "run.sh"):
        script = GPU / name
        assert os.access(script, os.X_OK), name
        subprocess.run(["bash", "-n", str(script)], check=True)


def test_a_failed_capture_keeps_and_prints_the_logs(tmp_path):
    daemon = tmp_path / "fishermand"
    daemon.write_text("#!/bin/sh\necho mock-daemon-says-no >&2\nexit 1\n", encoding="utf-8")
    daemon.chmod(0o755)
    out = tmp_path / "out"

    result = subprocess.run(
        [str(GPU / "run.sh"), str(daemon), str(out)],
        capture_output=True, text=True, timeout=60, check=False,
    )

    assert result.returncode != 0
    assert "mock-daemon-says-no" in (out / "fishermand.log").read_text(encoding="utf-8")
    assert "fishermand.log" in result.stdout
    assert "mock-daemon-says-no" in result.stdout
