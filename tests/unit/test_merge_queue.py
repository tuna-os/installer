"""Heavy tests run in the merge queue, and the required checks report on both.

A required check that no run reports blocks the queue forever, and a skipped
job counts as passing. So each workflow with a required check starts on
pull_request and merge_group without a path filter.
"""

import os
import subprocess
import sys
from pathlib import Path

import pytest
import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github" / "workflows"
SCRIPT = ROOT / "shared" / "ci" / "paths_changed.py"

# The checks the ruleset of `dev` requires: job name -> workflow.
REQUIRED = {
    "Build (production)": "flatpak.yml",
    "Flatpak gate": "flatpak.yml",
    "E2E": "e2e.yml",
    "Unit Tests": "go-test.yml",
    "Shared contract version": "python-test.yml",
    "Unit Tests (no display)": "python-test.yml",
    "UI Integration Tests (offscreen GTK)": "python-test.yml",
    "Recipe compliance": "recipe-compliance.yml",
    "Frontend Flatpaks": "flatpak-frontends.yml",
    "Rune E2E": "e2e-gnome-rune.yml",
    "Rune Flatpaks": "flatpak-gnome-rune.yml",
    "Rune Cargo Tests": "cargo-test-gnome-rune.yml",
}
# Those that stand for the jobs before them.
RESULTS = ["E2E", "Frontend Flatpaks", "Rune E2E", "Rune Flatpaks", "Rune Cargo Tests"]


def load(name):
    doc = yaml.safe_load((WORKFLOWS / name).read_text(encoding="utf-8"))
    doc["on"] = doc.pop(True, doc.get("on"))
    return doc


def job(check):
    [found] = {key for key, value in load(REQUIRED[check])["jobs"].items()
               if value.get("name") == check and "docs-skip" not in key}
    return load(REQUIRED[check])["jobs"][found]


@pytest.mark.parametrize("check", REQUIRED)
def test_a_required_check_reports_on_both_events(check):
    on = load(REQUIRED[check])["on"]
    for event in ("pull_request", "merge_group"):
        assert event in on, event
        assert "paths" not in (on[event] or {}), event
    assert "matrix" not in job(check).get("strategy", {})


@pytest.mark.parametrize("check", RESULTS)
def test_a_result_job_needs_every_job_and_fails_with_one(check):
    jobs = load(REQUIRED[check])["jobs"]
    result = job(check)
    assert sorted(result["needs"]) == sorted(k for k, v in jobs.items() if v != result)
    assert result["if"].startswith("always() &&")
    assert "contains(needs.*.result, 'failure')" in result["if"]
    [step] = result["steps"]
    for results, code in (("success skipped", 0), ("success failure", 1),
                          ("cancelled skipped", 1)):
        done = subprocess.run(["bash", "-e", "-c", step["run"]],
                              env={**os.environ, "RESULTS": results}, capture_output=True)
        assert done.returncode == code, results


def run(repo, base, head, paths):
    output = repo.parent / "github-output"
    output.write_text("", encoding="utf-8")
    subprocess.run(
        [sys.executable, str(SCRIPT)], cwd=repo, check=True, capture_output=True,
        env={**os.environ, "BASE": base, "HEAD": head, "PATHS": paths,
             "GITHUB_OUTPUT": str(output)})
    return output.read_text(encoding="utf-8").strip()


@pytest.mark.parametrize("path, expected", [
    ("kde-rune/src/main.rs", "true"),
    ("po/de.po", "true"),
    ("frontends/xfce/po/de.po", "true"),
    ("frontends/a/b/po/de.po", "false"),
    ("docs/a.md", "false"),
])
def test_paths_changed_reads_globs_like_a_paths_filter(tmp_path, path, expected):
    repo = tmp_path / "repo"
    repo.mkdir()

    def git(*args):
        return subprocess.run(
            ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid",
             "-c", "commit.gpgsign=false", *args],
            cwd=repo, check=True, capture_output=True, text=True).stdout.strip()

    git("init", "-q")
    git("commit", "-q", "--allow-empty", "-m", "base")
    base = git("rev-parse", "HEAD")
    (repo / path).parent.mkdir(parents=True, exist_ok=True)
    (repo / path).write_text("x", encoding="utf-8")
    git("add", "-A")
    git("commit", "-q", "-m", "change")
    paths = "*-rune/**\npo/**\nfrontends/*/po/**\n"
    assert run(repo, base, git("rev-parse", "HEAD"), paths) == f"run={expected}"
    assert run(repo, "", "", paths) == "run=true"
