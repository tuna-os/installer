"""flatpak-frontends.yml's changes job decides which imported frontends build.

The filter step is extracted from the workflow and run in a temporary git
repository. In the merge queue it must diff the whole group against
merge_group.base_sha. A pull request builds nothing.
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


def filter_outputs(repo, base, head, event="merge_group"):
    """Run the `changes` job's filter step; return `{frontend: 'true'|'false'}`."""
    changes = jobs()["changes"]
    step = next(s for s in changes["steps"] if s.get("id") == "filter")
    assert step["env"] == {
        "EVENT_NAME": "${{ github.event_name }}",
        "BASE": "${{ github.event.merge_group.base_sha }}",
        "HEAD": "${{ github.sha }}",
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
def test_the_queue_builds_only_matching_frontends(repo, paths, built):
    base = git(repo, "rev-parse", "HEAD")
    head = commit(repo, *paths)
    assert filter_outputs(repo, base, head) == expected(built)


@pytest.mark.parametrize("relative", _data.FILES)
def test_every_data_file_of_the_shared_package_builds_its_bundlers(repo, relative):
    """XFCE and Pantheon install each file of FILES."""
    base = git(repo, "rev-parse", "HEAD")
    head = commit(repo, f"shared/{relative}")
    built = filter_outputs(repo, base, head)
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
    head = commit(repo)
    assert filter_outputs(repo, base, head) == expected(("kde",))


def test_every_commit_of_a_group_counts(repo):
    """HEAD~1 alone would miss all but the last commit."""
    base = git(repo, "rev-parse", "HEAD")
    commit(repo, "frontends/kde/src/main.cpp")
    head = commit(repo, "frontends/niri/src/main.rs")
    assert filter_outputs(repo, base, head) == expected(("kde", "niri"))


@pytest.mark.parametrize("base", ["0" * 40, ""])
def test_an_unresolvable_base_builds_all_frontends(repo, base):
    head = commit(repo, "docs/a.md")
    assert filter_outputs(repo, base, head) == expected(FRONTENDS)


@pytest.mark.parametrize("event", ["push", "workflow_dispatch"])
def test_every_other_event_uses_commit_diff(repo, event):
    head = commit(repo, "frontends/niri/src/main.rs")
    assert filter_outputs(repo, "", head, event=event) == expected(("niri",))


def test_a_pull_request_builds_nothing():
    assert jobs()["changes"]["if"] == "github.event_name != 'pull_request'"
