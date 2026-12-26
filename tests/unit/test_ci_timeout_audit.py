"""Every non-reusable GitHub Actions job needs an explicit timeout."""

import pathlib
import re
import unittest

REPO = pathlib.Path(__file__).resolve().parents[2]
WORKFLOWS = REPO / ".github" / "workflows"
JOB_ID = re.compile(r"^  ([A-Za-z0-9_-]+):\s*(?:#.*)?$")
JOB_SETTING = re.compile(r"^    (uses|timeout-minutes):\s*(\S+)")


def non_reusable_jobs():
    """Return (workflow, job, timeout) for jobs that do not call workflows."""
    jobs = []
    for path in sorted((*WORKFLOWS.glob("*.yml"), *WORKFLOWS.glob("*.yaml"))):
        lines = path.read_text(encoding="utf-8").splitlines()
        in_jobs = False
        current_job = None
        settings = {}
        for line in lines:
            if line == "jobs:":
                in_jobs = True
                continue
            if not in_jobs:
                continue
            match = JOB_ID.match(line)
            if match:
                if current_job is not None and "uses" not in settings:
                    jobs.append((path.name, current_job, settings.get("timeout-minutes")))
                current_job = match.group(1)
                settings = {}
                continue
            if current_job is not None:
                match = JOB_SETTING.match(line)
                if match:
                    settings[match.group(1)] = match.group(2)
        if current_job is not None and "uses" not in settings:
            jobs.append((path.name, current_job, settings.get("timeout-minutes")))
    return jobs


def uncommented_long_caps(text):
    """Return line numbers of job caps above 60 minutes that have no comment."""
    lines = text.splitlines()
    found = []
    for index, line in enumerate(lines):
        match = JOB_SETTING.match(line)
        if not match or match.group(1) != "timeout-minutes":
            continue
        value = match.group(2)
        if not value.isdigit() or int(value) <= 60:
            continue
        above = lines[index - 1].lstrip() if index else ""
        if "#" not in line and not above.startswith("#"):
            found.append(index + 1)
    return found


class JobTimeoutAuditTest(unittest.TestCase):
    def test_every_non_reusable_job_sets_timeout_minutes(self):
        missing = [f"{workflow}:{job}" for workflow, job, timeout in non_reusable_jobs()
                   if timeout is None]
        self.assertEqual(missing, [], f"jobs without timeout-minutes: {missing}")

    def test_caps_above_60_minutes_have_a_comment(self):
        found = [f"{path.name}:{line}"
                 for path in sorted((*WORKFLOWS.glob("*.yml"), *WORKFLOWS.glob("*.yaml")))
                 for line in uncommented_long_caps(path.read_text(encoding="utf-8"))]
        self.assertEqual(found, [], f"caps above 60 without a comment: {found}")


if __name__ == "__main__":
    unittest.main()
