"""Keep the packaged GNOME branding workflow's host image catalog valid."""

import json
import pathlib
import subprocess

import yaml

REPO = pathlib.Path(__file__).resolve().parents[2]
WORKFLOW = REPO / ".github" / "workflows" / "flatpak.yml"


def test_packaged_branding_workflow_writes_valid_host_image_catalog(tmp_path):
    workflow = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    job = workflow["jobs"]["branding-sandbox"]
    step = next(
        step
        for step in job["steps"]
        if step.get("name") == "Stage canonical host identity"
    )
    command = next(
        line
        for line in step["run"].splitlines()
        if "sudo tee /etc/bootc-installer/images.json" in line
    )
    output = tmp_path / "images.json"
    command = command.replace(
        "| sudo tee /etc/bootc-installer/images.json", f"> {output}"
    )

    subprocess.run(
        [
            "bash",
            "-euo",
            "pipefail",
            "-c",
            f"image_ref='localhost/qualification/example:latest'; {command}",
        ],
        check=True,
    )

    catalog = json.loads(output.read_text(encoding="utf-8"))
    assert catalog["default_image"] == "localhost/qualification/example:latest"
    assert catalog["images"][0]["imgref"] == "localhost/qualification/example:latest"
