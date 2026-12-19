"""shared/ci/job_minutes.py: the numbers #577 asks for, on a fixture.

The fixture is two runs of workflow "E2E" on 2026-12-01 and 2026-12-02, with
jobs `build` and `install kde` plus one skipped job that must be ignored.
"""

import os
import subprocess
import sys
import unittest

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(REPO, "shared", "ci"))
import job_minutes  # noqa: E402

FIXTURE = os.path.join(REPO, "tests", "unit", "fixtures", "job_minutes")


class JobMinutesTest(unittest.TestCase):
    def setUp(self):
        self.report = job_minutes.analyse(job_minutes.load_jobs([FIXTURE]))
        self.wf = self.report["E2E"]["total"]

    def test_workflow_metrics(self):
        wf = self.wf
        self.assertEqual(wf["jobs"], 4)  # skipped job left out
        self.assertEqual(wf["runs"], 2)
        self.assertAlmostEqual(wf["job_minutes"], 60)
        self.assertAlmostEqual(wf["job_minutes_per_day"], 30)  # 2 calendar days
        self.assertAlmostEqual(wf["jobs_per_run"], 2)
        self.assertEqual(wf["peak_concurrent"], 2)
        self.assertAlmostEqual(wf["critical_path_mean_min"], 22.5)
        self.assertAlmostEqual(wf["critical_path_max_min"], 25)
        self.assertAlmostEqual(wf["failure_rate"], 0.25)
        self.assertAlmostEqual(wf["p95_min"], 20)
        self.assertAlmostEqual(wf["step_minutes"], 9)  # 3+1+3+2
        self.assertEqual(wf["suggested_timeout_minutes"], 30)

    def test_per_job_metrics(self):
        build = self.report["E2E"]["jobs"]["build"]
        self.assertEqual(build["jobs"], 2)
        self.assertAlmostEqual(build["job_minutes_per_day"], 15)
        self.assertEqual(build["peak_concurrent"], 1)
        self.assertAlmostEqual(build["failure_rate"], 0)
        self.assertAlmostEqual(build["step_minutes"], 6)
        self.assertEqual(build["suggested_timeout_minutes"], 30)
        kde = self.report["E2E"]["jobs"]["install kde"]
        self.assertAlmostEqual(kde["failure_rate"], 0.5)
        self.assertAlmostEqual(kde["step_minutes"], 3)
        self.assertAlmostEqual(kde["p95_min"], 20)

    def test_steps_regex_and_timeout_rounding(self):
        rep = job_minutes.analyse(job_minutes.load_jobs([FIXTURE]), steps_regex="run tests")
        self.assertAlmostEqual(rep["E2E"]["total"]["step_minutes"], 6)
        self.assertEqual(job_minutes.p95([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]), 10)

    def test_cli(self):
        r = subprocess.run(
            [sys.executable, "-I", os.path.join(REPO, "shared", "ci", "job_minutes.py"), FIXTURE],
            capture_output=True, text=True, check=True,
        )
        self.assertIn("== E2E", r.stdout)
        self.assertIn("install kde", r.stdout)


class FreeDiskTest(unittest.TestCase):
    def test_dry_run_deletes_nothing(self):
        r = subprocess.run(
            ["bash", os.path.join(REPO, "shared", "ci", "free_disk.sh"), "30", "--tool-cache", "--dry-run"],
            capture_output=True, text=True, check=True,
        )
        self.assertIn("would remove: /usr/share/dotnet", r.stdout)
        self.assertIn("would remove: /opt/hostedtoolcache", r.stdout)
        self.assertNotIn("removing /", r.stdout)


if __name__ == "__main__":
    unittest.main()
