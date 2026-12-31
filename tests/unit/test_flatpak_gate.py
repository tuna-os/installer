"""flatpak.yml's gate runs before the GNOME builds and decides if they run (#619).

The gate's shell step is taken from the workflow and run in a temporary git
repository. It may skip the builds only for a pull request whose every path
is on a short skip list; anything it does not know builds.
"""

import os
import subprocess
from pathlib import Path

import pytest
import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "flatpak.yml"
BUILDS = ("production", "production-aarch64", "devel")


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


def decide(repo, base, pr_head, event="pull_request"):
    """Run the step behind the gate's `build` output; return what it wrote."""
    gate = jobs()["gate"]
    step_id = gate["outputs"]["build"].split(".")[1]
    assert gate["outputs"]["build"] == f"${{{{ steps.{step_id}.outputs.build }}}}"
    step = next(s for s in gate["steps"] if s.get("id") == step_id)
    assert step["env"] == {
        "EVENT_NAME": "${{ github.event_name }}",
        "BASE": "${{ github.event.pull_request.base.sha }}",
        "PR_HEAD": "${{ github.event.pull_request.head.sha }}",
    }
    output = repo.parent / "github-output"
    output.write_text("", encoding="utf-8")
    subprocess.run(
        ["bash", "-e", "-c", step["run"]], cwd=repo, check=True, capture_output=True,
        env={**os.environ, "EVENT_NAME": event, "BASE": base, "PR_HEAD": pr_head,
             "GITHUB_OUTPUT": str(output)},
    )
    return output.read_text(encoding="utf-8").strip()


def test_the_three_builds_wait_for_the_gate_and_use_its_output():
    workflow = jobs()
    assert next(iter(workflow)) == "gate"
    assert workflow["gate"]["name"] == "Flatpak gate"
    for name in BUILDS:
        assert workflow[name]["needs"] == "gate", name
        assert workflow[name]["if"] == "needs.gate.outputs.build == 'true'", name
    assert workflow["branding-sandbox"]["needs"] == "production"


def test_the_gate_checks_the_manifests():
    runs = "\n".join(s.get("run", "") for s in jobs()["gate"]["steps"])
    assert "python3 shared/ci/flatpak_manifest.py flatpak/org.bootcinstaller.*.json" in runs
    assert "python3 flatpak/generate-devel.py --check" in runs


@pytest.mark.parametrize("paths, build", [
    (["docs/RELEASE.md", "docs/screenshots/a.png"], "false"),
    (["frontends/kde/src/main.cpp"], "false"),
    ([".tekton/flatpak.yaml", "README.md"], "false"),
    (["docs/RELEASE.md", "bootc_installer/new.py"], "true"),
    (["shared/flatpak/go.json"], "true"),
    (["flatpak/org.bootcinstaller.Installer.json"], "true"),
    (["fisherman/fisherman/go.mod"], "true"),
    (["data/notes.md"], "true"),
    (["a-new-directory/file"], "true"),
    ([], "true"),
])
def test_a_pull_request_skips_only_when_every_path_is_on_the_skip_list(repo, paths, build):
    base = git(repo, "rev-parse", "HEAD")
    assert decide(repo, base, commit(repo, *paths)) == f"build={build}"


def test_a_file_moved_into_docs_still_builds(repo):
    """Rename detection would list only the new path."""
    base = git(repo, "rev-parse", "HEAD")
    (repo / "docs").mkdir()
    git(repo, "mv", "bootc_installer/main.py", "docs/main.py")
    assert decide(repo, base, commit(repo)) == "build=true"


@pytest.mark.parametrize("base", ["0" * 40, ""])
def test_an_unresolvable_base_builds(repo, base):
    assert decide(repo, base, commit(repo, "docs/a.md")) == "build=true"


@pytest.mark.parametrize("pr_head", ["0" * 40, ""])
def test_an_unresolvable_pr_head_builds(repo, pr_head):
    base = git(repo, "rev-parse", "HEAD")
    commit(repo, "docs/a.md")
    assert decide(repo, base, pr_head) == "build=true"


def test_a_stale_base_sha_ignores_unrelated_base_commits(repo):
    """A PR opened before a base update must skip when only its files are skipped (#713)."""
    stale_base = git(repo, "rev-parse", "HEAD")
    git(repo, "checkout", "-q", "-b", "pr")
    pr_head = commit(repo, "frontends/kde/src/main.cpp")

    # Base branch advances with a GNOME change after the PR opened.
    git(repo, "checkout", "-q", "-")
    commit(repo, "bootc_installer/other.py")
    # GitHub checks out the synthetic merge commit (base + PR) as HEAD.
    git(repo, "merge", "--no-ff", "-q", "-m", "merge PR", "pr")

    assert decide(repo, stale_base, pr_head) == "build=false"


@pytest.mark.parametrize("event", ["push", "merge_group", "workflow_dispatch"])
def test_every_other_event_builds(repo, event):
    base = git(repo, "rev-parse", "HEAD")
    assert decide(repo, base, commit(repo, "docs/a.md"), event) == "build=true"
