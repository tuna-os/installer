"""Docs-only pull requests run the documentation reference check, not the suites."""

import os
import shutil
import subprocess
import tempfile
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
WORKFLOW = REPO / ".github" / "workflows" / "python-test.yml"
DOC_CHECKER = REPO / "tests" / "unit" / "test_doc_references.py"


def _git(repo, *args):
    return subprocess.run(
        ["git", *args], cwd=repo, check=True, capture_output=True, text=True
    ).stdout.strip()


def test_docs_only_workflow_checks_changed_references_and_skips_suites():
    workflow = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    jobs = workflow["jobs"]

    docs_job = jobs["unit-docs-skip"]
    assert docs_job["if"] == "needs.changes.outputs.docs_only == 'true'"
    steps = docs_job["steps"]
    checkout = next(step for step in steps if "uses" in step)
    assert checkout["uses"].startswith("actions/checkout@")
    assert checkout["with"]["fetch-depth"] == 0

    base_step = next(step for step in steps if "merge-base" in step.get("run", ""))
    assert "DOC_REFS_BASE=" in base_step["run"]
    assert base_step["env"] == {
        "BASE": "${{ github.event.pull_request.base.sha }}",
        "HEAD": "${{ github.event.pull_request.head.sha }}",
    }
    checker_step = next(
        step for step in steps if "test_doc_references.py" in step.get("run", "")
    )
    assert "python3 tests/unit/test_doc_references.py" in checker_step["run"]
    docs_runs = "\n".join(step.get("run", "") for step in steps)
    assert "pytest tests/unit/" not in docs_runs
    assert "tests/ui/" not in docs_runs
    assert "ruff" not in docs_runs

    for job_name in ("unit", "ui"):
        assert jobs[job_name]["if"] == "needs.changes.outputs.docs_only != 'true'"

    with tempfile.TemporaryDirectory() as tmp:
        repo = Path(tmp)
        _git(repo, "init", "-q")
        _git(repo, "config", "user.email", "test@example.com")
        _git(repo, "config", "user.name", "Test")
        checker = repo / "tests" / "unit" / "test_doc_references.py"
        checker.parent.mkdir(parents=True)
        shutil.copyfile(DOC_CHECKER, checker)
        (repo / "docs").mkdir()
        doc = repo / "docs" / "page.md"
        doc.write_text("valid\n", encoding="utf-8")
        _git(repo, "add", ".")
        _git(repo, "commit", "-qm", "base")
        base = _git(repo, "rev-parse", "HEAD")

        doc.write_text("[broken](missing.md)\n", encoding="utf-8")
        _git(repo, "commit", "-qam", "broken docs")
        env = os.environ.copy()
        env["DOC_REFS_BASE"] = base
        result = subprocess.run(
            ["python3", str(checker)],
            cwd=repo,
            env=env,
            capture_output=True,
            text=True,
        )
        assert result.returncode != 0
        assert "docs/page.md:1: link 'missing.md' does not resolve" in result.stderr
