"""python-test.yml's changes job decides whether a PR only touches docs.

The filter step is extracted from the workflow and run in a temporary git
repository. On pull_request events it must diff only the PR's own changes
(via three-dot diff against HEAD without rename detection), even when the base
branch and PR head have diverged (#713).
"""

import os
import subprocess
from pathlib import Path

import pytest
import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "python-test.yml"


def jobs():
    return yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))["jobs"]


def git(repo, *args):
    return subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid",
         "-c", "commit.gpgsign=false", *args],
        cwd=repo, check=True, capture_output=True, text=True,
    ).stdout.strip()


def commit(repo, *paths):
    for path in paths:
        target = repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(f"content of {path}\n", encoding="utf-8")
    git(repo, "add", "-A")
    git(repo, "commit", "-q", "--allow-empty", "-m", "change")
    return git(repo, "rev-parse", "HEAD")


@pytest.fixture
def repo(tmp_path):
    path = tmp_path / "repo"
    path.mkdir()
    git(path, "init", "-q")
    commit(path, "bootc_installer/main.py")
    return path


def filter_outputs(repo, base, head, event="pull_request"):
    """Run the `changes` job's filter step; return what it wrote."""
    changes = jobs()["changes"]
    step_id = changes["outputs"]["docs_only"].split(".")[1]
    assert changes["outputs"]["docs_only"] == f"${{{{ steps.{step_id}.outputs.docs_only }}}}"
    step = next(s for s in changes["steps"] if s.get("id") == step_id)
    assert step["env"] == {
        "EVENT_NAME": "${{ github.event_name }}",
        "BASE": "${{ github.event.pull_request.base.sha }}",
        "HEAD": "${{ github.event.pull_request.head.sha || github.sha }}",
    }
    output = repo.parent / "github-output"
    output.write_text("", encoding="utf-8")
    subprocess.run(
        ["bash", "-e", "-c", step["run"]], cwd=repo, check=True, capture_output=True,
        env={
            **os.environ,
            "EVENT_NAME": event,
            "BASE": base,
            "HEAD": head,
            "GITHUB_OUTPUT": str(output),
        },
    )
    return output.read_text(encoding="utf-8").strip()


def test_suites_wait_for_changes_and_use_its_output():
    workflow = jobs()
    assert next(iter(workflow)) == "changes"
    checkout = next(s for s in workflow["changes"]["steps"] if "uses" in s)
    assert checkout["with"]["fetch-depth"] == 0
    for name in ("unit", "ui"):
        assert workflow[name]["needs"] == "changes", name
        assert workflow[name]["if"] == "needs.changes.outputs.docs_only != 'true'", name
    for name in ("unit-docs-skip", "ui-docs-skip"):
        assert workflow[name]["needs"] == "changes", name
        assert workflow[name]["if"] == "needs.changes.outputs.docs_only == 'true'", name


@pytest.mark.parametrize("paths, docs_only", [
    (["docs/RELEASE.md", "docs/screenshots/a.png"], "true"),
    (["README.md", "CLAUDE.md"], "true"),
    ([".github/CONTRIBUTING.md"], "true"),
    (["docs/RELEASE.md", "bootc_installer/new.py"], "false"),
    (["tests/unit/test_a.py"], "false"),
    ([".github/workflows/python-test.yml"], "false"),
    ([], "false"),
])
def test_pull_request_skips_suites_only_when_every_path_is_docs(repo, paths, docs_only):
    base = git(repo, "rev-parse", "HEAD")
    head = commit(repo, *paths)
    assert filter_outputs(repo, base, head) == f"docs_only={docs_only}"


def test_a_file_moved_into_docs_still_runs_suites(repo):
    """Rename detection would list only the new path."""
    base = git(repo, "rev-parse", "HEAD")
    (repo / "docs").mkdir()
    git(repo, "mv", "bootc_installer/main.py", "docs/main.py")
    head = commit(repo)
    assert filter_outputs(repo, base, head) == "docs_only=false"


def test_a_stale_base_sha_ignores_unrelated_base_commits(repo):
    """A PR branched before a base update must skip when only its files are docs (#713)."""
    git(repo, "checkout", "-q", "-b", "pr")
    pr_head = commit(repo, "docs/guide.md")

    # Base branch advances with a code change after the PR branched off.
    git(repo, "checkout", "-q", "-")
    advanced_base = commit(repo, "bootc_installer/other.py")

    assert filter_outputs(repo, advanced_base, pr_head) == "docs_only=true"


@pytest.mark.parametrize("base", ["0" * 40, ""])
def test_an_unresolvable_base_runs_suites(repo, base):
    head = commit(repo, "docs/a.md")
    assert filter_outputs(repo, base, head) == "docs_only=false"


@pytest.mark.parametrize("head", ["0" * 40, ""])
def test_an_unresolvable_head_runs_suites(repo, head):
    base = git(repo, "rev-parse", "HEAD")
    commit(repo, "docs/a.md")
    assert filter_outputs(repo, base, head) == "docs_only=false"


@pytest.mark.parametrize("event", ["push", "merge_group", "workflow_dispatch"])
def test_every_other_event_runs_suites(repo, event):
    base = git(repo, "rev-parse", "HEAD")
    head = commit(repo, "docs/a.md")
    assert filter_outputs(repo, base, head, event=event) == "docs_only=false"
