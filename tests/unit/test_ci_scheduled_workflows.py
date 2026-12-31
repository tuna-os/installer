"""Keep scheduled workflow runs deduplicated and staggered."""

import pathlib

import yaml

REPO = pathlib.Path(__file__).resolve().parents[2]
WORKFLOWS = REPO / ".github" / "workflows"
SCHEDULED = {
    "nightly.yml": "13 19 * * 0",
    "walkthrough.yml": "41 11 * * *",
    "published-freshness.yml": "23 22 * * *",
    "release-gate.yml": "17 */6 * * *",
}
SCHEDULE_GATE = (
    "tuna-os/ci/.github/workflows/reusable-schedule-gate.yml"
    "@90c6227399752d716eaca106e9ce9b3463c1ddcb"
)


def load(name):
    doc = yaml.safe_load((WORKFLOWS / name).read_text(encoding="utf-8"))
    doc["on"] = doc.pop(True, doc.get("on"))
    return doc


def test_scheduled_workflows_have_staggered_crons():
    cron_by_workflow = {}
    for name in SCHEDULED:
        schedules = load(name)["on"]["schedule"]
        assert len(schedules) == 1, name
        cron_by_workflow[name] = schedules[0]["cron"]

    assert cron_by_workflow == SCHEDULED
    minute_hours = [tuple(cron.split()[:2]) for cron in cron_by_workflow.values()]
    assert len(minute_hours) == len(set(minute_hours))


def test_nightly_and_walkthrough_gate_only_duplicate_schedule_runs():
    for name in ("nightly.yml", "walkthrough.yml"):
        workflow = load(name)
        assert workflow["permissions"]["actions"] == "read"
        assert workflow["jobs"]["gate"]["uses"] == SCHEDULE_GATE
        source = (WORKFLOWS / name).read_text(encoding="utf-8")
        assert (
            "# The reusable schedule gate needs actions: read to check for successful "
            "runs of this workflow at the same SHA."
        ) in source
        assert f"{SCHEDULE_GATE} # main" in source
        assert "zizmor: ignore[ref-version-mismatch]" in source
        for job_name, job in workflow["jobs"].items():
            if job_name == "gate":
                continue
            needs = job["needs"]
            assert needs == "gate" or "gate" in needs
            assert "needs.gate.outputs.skip != 'true'" in job["if"]

    nightly = load("nightly.yml")
    report = nightly["jobs"]["report-schedule-failure"]
    assert "gate" in report["needs"]
    assert "needs.gate.outputs.skip != 'true'" in report["if"]


def test_nightly_gate_failure_is_reported_as_a_sweep_failure():
    report = load("nightly.yml")["jobs"]["report-schedule-failure"]
    assert report["env"]["GATE_RESULT"] == "${{ needs.gate.result }}"
    script = report["steps"][0]["run"]
    assert '"$GATE_RESULT"' in script
    assert 'success|skipped) ;;' in script
    assert '*) failed=true ;;' in script


def test_workflow_concurrency_serializes_without_cancelling_runs():
    for name in ("walkthrough.yml", "published-freshness.yml"):
        concurrency = load(name)["concurrency"]
        assert concurrency == {
            "group": "${{ github.workflow }}-${{ github.ref }}",
            "cancel-in-progress": False,
        }


def test_release_gate_keeps_six_hour_catchup_without_a_sha_gate():
    gate = load("release-gate.yml")
    assert gate["on"]["schedule"] == [{"cron": SCHEDULED["release-gate.yml"]}]
    assert "concurrency" not in gate
    assert all(job.get("uses") != SCHEDULE_GATE for job in gate["jobs"].values())

