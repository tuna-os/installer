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


def cites_p95_source(comment):
    """True when a comment names a measurement run, or a p95 it does not deny."""
    if re.search(r"\brun \d+", comment):
        return True
    return "p95" in comment and not re.search(r"\bno\b[^;,.]*\bp95\b", comment)


def uncommented_long_caps(text):
    """Return line numbers of caps above 60 minutes with no p95 source comment."""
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
        comment = line.partition("#")[2]
        if above.startswith("#"):
            comment = f"{above} {comment}"
        if not cites_p95_source(comment):
            found.append(index + 1)
    return found


class JobTimeoutAuditTest(unittest.TestCase):
    def test_every_non_reusable_job_sets_timeout_minutes(self):
        missing = [f"{workflow}:{job}" for workflow, job, timeout in non_reusable_jobs()
                   if timeout is None]
        self.assertEqual(missing, [], f"jobs without timeout-minutes: {missing}")

    def test_long_cap_comment_must_give_its_p95_source(self):
        cap = "    timeout-minutes: {}"
        cases = [
            (cap.format(90), [1]),
            (cap.format(90) + " # retried build", [1]),
            ("    # Above 60: no p95 measured yet.\n" + cap.format(90), [2]),
            (cap.format(90) + " # p95 58 min over 30 days", []),
            ("    # Above 60: see ci-setup-tax run 123.\n" + cap.format(90), []),
            (cap.format(60), []),
        ]
        for text, expected in cases:
            with self.subTest(text=text):
                self.assertEqual(uncommented_long_caps(text), expected)

    def test_caps_above_60_minutes_cite_a_p95_source(self):
        found = [f"{path.name}:{line}"
                 for path in sorted((*WORKFLOWS.glob("*.yml"), *WORKFLOWS.glob("*.yaml")))
                 for line in uncommented_long_caps(path.read_text(encoding="utf-8"))]
        self.assertEqual(found, [], f"caps above 60 without a p95 source comment: {found}")


if __name__ == "__main__":
    unittest.main()
