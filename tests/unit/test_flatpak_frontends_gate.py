"""flatpak-frontends.yml's changes job decides which imported frontends build.

The filter step is extracted from the workflow and run in a temporary git
repository. On pull_request events it must diff only the PR's own changes
(via three-dot diff against pull_request.head.sha), even when
pull_request.base.sha is stale relative to the synthetic merge commit (#713).
"""

import os
import subprocess
import sys
from pathlib import Path

import pytest
import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "flatpak-frontends.yml"
FRONTENDS = ("kde", "cosmic", "niri", "xfce", "pantheon")
sys.path.insert(0, str(ROOT / "shared" / "python"))
from bootc_shared import _data  # noqa: E402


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


def expected(built):
    built_set = set(built)
    return {name: "true" if name in built_set else "false" for name in FRONTENDS}


@pytest.fixture
def repo(tmp_path):
    path = tmp_path / "repo"
    path.mkdir()
    git(path, "init", "-q")
    commit(
        path,
        "bootc_installer/main.py",
        *(f"frontends/{name}/README.md" for name in FRONTENDS),
    )
    return path


def filter_outputs(repo, base, head, pr_head, event="pull_request"):
    """Run the `changes` job's filter step; return `{frontend: 'true'|'false'}`."""
    changes = jobs()["changes"]
    step = next(s for s in changes["steps"] if s.get("id") == "filter")
    assert step["env"] == {
        "EVENT_NAME": "${{ github.event_name }}",
        "BASE": "${{ github.event.pull_request.base.sha }}",
        "HEAD": "${{ github.sha }}",
        "PR_HEAD": "${{ github.event.pull_request.head.sha }}",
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
            "PR_HEAD": pr_head,
            "GITHUB_OUTPUT": str(output),
        },
    )
    lines = [line for line in output.read_text(encoding="utf-8").splitlines() if line]
    return dict(line.split("=", 1) for line in lines)


def test_each_frontend_waits_for_changes_and_uses_its_output():
    workflow = jobs()
    assert next(iter(workflow)) == "changes"
    checkout = next(s for s in workflow["changes"]["steps"] if "uses" in s)
    assert checkout["with"]["fetch-depth"] == 0
    for name in FRONTENDS:
        assert workflow["changes"]["outputs"][name] == f"${{{{ steps.filter.outputs.{name} }}}}"
        assert workflow[name]["needs"] == "changes", name
        assert workflow[name]["if"] == f"needs.changes.outputs.{name} == 'true'", name


@pytest.mark.parametrize("paths, built", [
    (["docs/RELEASE.md", "bootc_installer/main.py"], ()),
    (["frontends/kde/src/main.cpp"], ("kde",)),
    (["frontends/cosmic/src/main.rs"], ("cosmic",)),
    (["shared/rust/src/branding.rs"], ("cosmic",)),
    (["frontends/niri/src/main.rs"], ("niri",)),
    (["shared/python/bootc_shared/probe.py"], ("xfce", "pantheon")),
    (["shared/progress/dry-run-transcript.ndjson"], ("xfce", "pantheon")),
    (["shared/companion/form.html"], ("xfce", "pantheon")),
    (["shared/recipe/fisherman-recipe.schema.json"], FRONTENDS),
    (["fisherman"], FRONTENDS),
    ([".github/workflows/flatpak-frontends.yml"], FRONTENDS),
    ([], ()),
])
def test_pull_request_triggers_only_matching_frontends(repo, paths, built):
    base = git(repo, "rev-parse", "HEAD")
    pr_head = commit(repo, *paths)
    assert filter_outputs(repo, base, pr_head, pr_head) == expected(built)


@pytest.mark.parametrize("relative", _data.FILES)
def test_every_data_file_of_the_shared_package_builds_its_bundlers(repo, relative):
    """XFCE and Pantheon install each file of FILES."""
    base = git(repo, "rev-parse", "HEAD")
    pr_head = commit(repo, f"shared/{relative}")
    built = filter_outputs(repo, base, pr_head, pr_head)
    assert (built["xfce"], built["pantheon"]) == ("true", "true")


def test_a_change_to_the_phone_form_walks_the_gtk_frontends_in_a_browser():
    """The form was in bootc_installer/, which the walkthrough's filter covers."""
    workflow = yaml.safe_load(
        (ROOT / ".github" / "workflows" / "browser-walkthrough.yml").read_text(encoding="utf-8"))
    triggers = workflow[True]  # YAML reads the key `on` as a boolean.
    for event in ("push", "pull_request"):
        assert "shared/companion/**" in triggers[event]["paths"], event


def test_a_file_moved_out_of_a_frontend_still_builds_it(repo):
    """Rename detection would list only the new path."""
    base = git(repo, "rev-parse", "HEAD")
    (repo / "docs").mkdir()
    git(repo, "mv", "frontends/kde/README.md", "docs/kde.md")
    pr_head = commit(repo)
    assert filter_outputs(repo, base, pr_head, pr_head) == expected(("kde",))


def test_a_stale_base_sha_ignores_unrelated_base_commits(repo):
    """A PR opened before a base update must not pick up unrelated base commits (#713)."""
    stale_base = git(repo, "rev-parse", "HEAD")
    git(repo, "checkout", "-q", "-b", "pr")
    pr_head = commit(repo, "frontends/kde/src/main.cpp")

    # Base branch advances after the PR opened with changes for other frontends.
    git(repo, "checkout", "-q", "-")
    commit(repo, "frontends/cosmic/src/main.rs", "shared/recipe/schema.json")
    # GitHub checks out the synthetic merge commit (base + PR) as github.sha.
    git(repo, "merge", "--no-ff", "-q", "-m", "merge PR", "pr")
    merge_head = git(repo, "rev-parse", "HEAD")

    assert filter_outputs(repo, stale_base, merge_head, pr_head) == expected(("kde",))


@pytest.mark.parametrize("base", ["0" * 40, ""])
def test_an_unresolvable_base_builds_all_frontends(repo, base):
    pr_head = commit(repo, "docs/a.md")
    assert filter_outputs(repo, base, pr_head, pr_head) == expected(FRONTENDS)


@pytest.mark.parametrize("pr_head", ["0" * 40, ""])
def test_an_unresolvable_pr_head_builds_all_frontends(repo, pr_head):
    base = git(repo, "rev-parse", "HEAD")
    head = commit(repo, "docs/a.md")
    assert filter_outputs(repo, base, head, pr_head) == expected(FRONTENDS)


@pytest.mark.parametrize("event", ["push", "merge_group", "workflow_dispatch"])
def test_every_other_event_uses_commit_diff(repo, event):
    head = commit(repo, "frontends/niri/src/main.rs")
    assert filter_outputs(repo, "", head, "", event=event) == expected(("niri",))
