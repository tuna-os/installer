"""`lockfile` and `zizmor` are to be required checks (tuna-os/.github#377).

A required check that never reports blocks the merge, so the workflow that
makes them must start on every pull request and in the merge queue.
"""

import pathlib

import yaml

WORKFLOW = (pathlib.Path(__file__).resolve().parents[2]
            / ".github" / "workflows" / "actions-security.yml")


def triggers():
    doc = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    # YAML 1.1 reads the key `on` as the boolean true.
    return doc[True]


def test_every_pull_request_starts_the_workflow():
    assert "pull_request" in triggers()
    assert not triggers()["pull_request"], "a filter leaves the checks unreported"


def test_the_merge_queue_starts_the_workflow():
    assert "merge_group" in triggers()


def test_pushes_to_dev_and_manual_runs_stay():
    assert triggers()["push"] == {"branches": ["dev"]}
    assert "workflow_dispatch" in triggers()
