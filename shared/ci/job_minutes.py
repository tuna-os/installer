#!/usr/bin/env python3
"""Job-minute report for the setup-tax baselines (issue #577).

Reads the JSON that `gh api repos/{owner}/{repo}/actions/runs/{id}/jobs`
prints (one file, or a directory of such files; a bare list of jobs works
too) and reports, per workflow and per job:

- job-minutes per day (calendar days from the first to the last job)
- jobs per run, peak concurrent jobs, wall-clock critical path per run
- failure rate, p95 job duration (nearest rank)
- minutes spent in steps whose name matches --steps
- suggested timeout-minutes: ceil(1.5 x p95)

Skipped, cancelled-before-start and unfinished jobs are left out.

    python3 shared/ci/job_minutes.py DIR_OR_FILE... [--steps REGEX] [--json]
"""

from __future__ import annotations

import argparse
import collections
import datetime as dt
import json
import math
import os
import re
import sys

DEFAULT_STEPS = r"free disk|Initialize containers"
FAILED = {"failure", "timed_out", "cancelled", "startup_failure"}


def _ts(value):
    return dt.datetime.fromisoformat(value.replace("Z", "+00:00"))


def load_jobs(paths):
    """Return the list of job dicts found in the files (or directories)."""
    files = []
    for path in paths:
        if os.path.isdir(path):
            for name in sorted(os.listdir(path)):
                if name.endswith(".json"):
                    files.append(os.path.join(path, name))
        else:
            files.append(path)
    jobs = []
    for f in files:
        with open(f, encoding="utf-8") as fh:
            data = json.load(fh)
        jobs.extend(data["jobs"] if isinstance(data, dict) else data)
    return jobs


def _usable(job):
    return (
        job.get("started_at")
        and job.get("completed_at")
        and job.get("conclusion") not in (None, "skipped")
    )


def p95(values):
    """Nearest-rank 95th percentile."""
    ordered = sorted(values)
    return ordered[max(math.ceil(0.95 * len(ordered)), 1) - 1]


def peak_concurrent(intervals):
    events = []
    for start, end in intervals:
        events.append((start, 1))
        events.append((end, -1))
    events.sort(key=lambda e: (e[0], e[1]))  # an end sorts before a start
    cur = peak = 0
    for _, delta in events:
        cur += delta
        peak = max(peak, cur)
    return peak


def _summary(jobs, pattern, days):
    spans = [(_ts(j["started_at"]), _ts(j["completed_at"])) for j in jobs]
    mins = [(e - s).total_seconds() / 60 for s, e in spans]
    step_min = 0.0
    for j in jobs:
        for st in j.get("steps") or []:
            if pattern.search(st.get("name", "")) and st.get("started_at") and st.get("completed_at"):
                step_min += (_ts(st["completed_at"]) - _ts(st["started_at"])).total_seconds() / 60
    runs = collections.defaultdict(list)
    for j, span in zip(jobs, spans):
        runs[j.get("run_id")].append(span)
    paths = [max(e for _, e in r) - min(s for s, _ in r) for r in runs.values()]
    paths = [p.total_seconds() / 60 for p in paths]
    failed = sum(1 for j in jobs if j["conclusion"] in FAILED)
    p = p95(mins)
    return {
        "jobs": len(jobs),
        "runs": len(runs),
        "job_minutes": sum(mins),
        "job_minutes_per_day": sum(mins) / days,
        "jobs_per_run": len(jobs) / len(runs),
        "peak_concurrent": peak_concurrent(spans),
        "critical_path_mean_min": sum(paths) / len(paths),
        "critical_path_max_min": max(paths),
        "failure_rate": failed / len(jobs),
        "p95_min": p,
        "step_minutes": step_min,
        "suggested_timeout_minutes": math.ceil(1.5 * p),
    }


def analyse(jobs, steps_regex=DEFAULT_STEPS, days=None):
    """Return {workflow: {"total": summary, "jobs": {name: summary}}}."""
    pattern = re.compile(steps_regex, re.I)
    jobs = [j for j in jobs if _usable(j)]
    if not jobs:
        return {}
    if days is None:
        firsts = [_ts(j["started_at"]).date() for j in jobs]
        lasts = [_ts(j["completed_at"]).date() for j in jobs]
        days = (max(lasts) - min(firsts)).days + 1
    by_wf = collections.defaultdict(list)
    for j in jobs:
        by_wf[j.get("workflow_name") or "?"].append(j)
    report = {}
    for wf, wjobs in sorted(by_wf.items()):
        by_job = collections.defaultdict(list)
        for j in wjobs:
            by_job[j["name"]].append(j)
        report[wf] = {
            "total": _summary(wjobs, pattern, days),
            "jobs": {n: _summary(js, pattern, days) for n, js in sorted(by_job.items())},
        }
    return report


def render(report):
    out = []
    head = (
        f"{'':34} {'jobs':>5} {'min/day':>8} {'jobs/run':>8} {'peak':>4} "
        f"{'path(mean/max)':>15} {'fail%':>6} {'p95':>6} {'steps':>7} {'timeout':>7}"
    )
    for wf, data in report.items():
        out.append(f"== {wf}")
        out.append(head)
        rows = [("(workflow)", data["total"])] + list(data["jobs"].items())
        for name, s in rows:
            out.append(
                f"{name[:34]:34} {s['jobs']:>5} {s['job_minutes_per_day']:>8.1f} "
                f"{s['jobs_per_run']:>8.2f} {s['peak_concurrent']:>4} "
                f"{s['critical_path_mean_min']:>7.1f}/{s['critical_path_max_min']:<7.1f} "
                f"{s['failure_rate'] * 100:>6.1f} {s['p95_min']:>6.1f} "
                f"{s['step_minutes']:>7.1f} {s['suggested_timeout_minutes']:>7}"
            )
        out.append("")
    return "\n".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("paths", nargs="+", help="JSON file(s) or directories")
    ap.add_argument("--steps", default=DEFAULT_STEPS, help="regex for setup-tax step names")
    ap.add_argument("--days", type=float, help="override the day count")
    ap.add_argument("--json", action="store_true", help="print JSON")
    args = ap.parse_args(argv)
    report = analyse(load_jobs(args.paths), args.steps, args.days)
    print(json.dumps(report, indent=2) if args.json else render(report))
    return 0


if __name__ == "__main__":
    sys.exit(main())
