#!/usr/bin/env python3
"""Report the PyPI and npm packages that a workflow job installs when it runs.

A step such as `pip install pytest` takes the newest upload of that name at
the minute the job runs. No commit and no review is between that upload and
the job, and the package code runs with all that the job holds. The rule
has two levels:

- hashed: a job that holds a write permission, or a secret other than
  GITHUB_TOKEN, installs only from a file with hashes:
  `pip install --require-hashes -r <file>` or `npm ci`.
- exact: each other job names an exact version (`pytest==9.2.0`,
  `playwright@1.56.1`), or installs from a requirements file.

A job with no `permissions` key, in a workflow that has none, takes the
defaults of the repository. The file does not say what they are, so the
job is at the hashed level.

This script reads `.github/workflows/*.yml` and prints each install that
does not follow the level of its job. It is a report: the exit status is 0.
With `--strict` the exit status is 1 when the report has a line.

    python3 shared/ci/job_installs.py [--repo .] [--strict]

Limits: it reads the text of `run:` steps only. It does not see an install
in a script that a step calls or in an action, and it does not read apt,
cargo or go installs.
"""

from __future__ import annotations

import argparse
import collections
import os
import re
import shlex
import sys

import yaml

HASHED = "hashed"
EXACT = "exact"

Finding = collections.namedtuple("Finding", "workflow job level command problem")

SECRET = re.compile(r"\bsecrets\.([A-Za-z0-9_]+)")
ASSIGNMENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*=")
REDIRECT = re.compile(r"\d*[<>]")
REDIRECT_ONLY = re.compile(r"\d*[<>]+&?")
PIP = re.compile(r"pip[0-9.]*")
PYTHON = re.compile(r"python[0-9.]*")
PIP_EXACT = re.compile(r"[A-Za-z0-9._-]+(\[[^\]]+\])?==[^*,;]+")
NPM_EXACT = re.compile(r"(@[^/@]+/)?[^/@]+@\d+\.\d+\.\d+[0-9A-Za-z.+-]*")
# pip options that take the next word as their value.
PIP_VALUE_OPTIONS = {
    "-c", "--constraint", "-i", "--index-url", "--extra-index-url", "-f", "--find-links",
    "-t", "--target", "--prefix", "--root", "--python-version", "--platform", "--abi",
    "--implementation", "--only-binary", "--no-binary", "--cache-dir", "--progress-bar",
    "--upgrade-strategy", "--report", "--src", "--config-settings", "-C",
}
NPX_VALUE_OPTIONS = {"-p", "--package", "-c", "--call"}


def job_level(workflow, job):
    """(level, why) for one job of a parsed workflow."""
    permissions = job.get("permissions", workflow.get("permissions"))
    if permissions is None:
        return HASHED, "it has no `permissions` key"
    if permissions == "write-all" or (
            isinstance(permissions, dict) and "write" in permissions.values()):
        return HASHED, "it has a write permission"
    # A workflow-level `env` reaches each job.
    text = yaml.safe_dump([job, workflow.get("env")])
    secrets = sorted({name for name in SECRET.findall(text) if name != "GITHUB_TOKEN"})
    if secrets:
        return HASHED, "it holds " + ", ".join(secrets)
    return EXACT, ""


def commands(script):
    """Each simple command of a shell script, as a list of words.

    A line that is not shell (a here-document in another language) can have
    a quote with no end. Such a line has no command.
    """
    for line in script.replace("\\\n", " ").splitlines():
        lexer = shlex.shlex(line, posix=True, punctuation_chars="&|;")
        lexer.whitespace_split = True
        try:
            words = list(lexer)
        except ValueError:
            continue
        command, skip = [], False
        for word in words:
            if skip:
                skip = False
            elif word and set(word) <= set("&|;"):
                if command:
                    yield command
                command = []
            elif REDIRECT_ONLY.fullmatch(word):
                skip = True
            elif not REDIRECT.match(word):
                command.append(word)
        if command:
            yield command


def _strip_prefix(words):
    words = list(words)
    while words and (words[0] in ("sudo", "exec", "time") or ASSIGNMENT.match(words[0])):
        words.pop(0)
    return words


def _arguments(words, value_options):
    """(options, others): the words that start with `-`, and the rest."""
    options, others, skip = [], [], False
    for word in words:
        if skip:
            skip = False
        elif word.startswith("-"):
            options.append(word.split("=", 1)[0])
            skip = word in value_options
        else:
            others.append(word)
    return options, others


def _is_path(word):
    return word.startswith((".", "/", "~"))


def _check_pip(words, level):
    options, others = _arguments(words, PIP_VALUE_OPTIONS | {"-r", "--requirement",
                                                               "-e", "--editable"})
    packages = [word for word in others if not _is_path(word)]
    if level == HASHED:
        if "--require-hashes" in options and not packages:
            return ""
        return "use `pip install --require-hashes -r <file>`"
    loose = [word for word in packages if not PIP_EXACT.fullmatch(word)]
    return "no exact version: " + ", ".join(loose) if loose else ""


def _npm_name(spec):
    return spec[:spec.rindex("@")] if "@" in spec[1:] else spec


def check_job(workflow_name, job_name, level, why, scripts):
    """The findings of one job. `scripts` are its `run:` texts, in order."""
    findings = []
    locked = False  # `npm ci` ran: node_modules is what the lockfile says
    local = set()  # the packages that an earlier npm install named

    def report(words, problem):
        if level == HASHED:
            problem = f"{problem}, because {why}"
        findings.append(Finding(workflow_name, job_name, level, " ".join(words), problem))

    for script in scripts:
        for words in commands(script):
            words = _strip_prefix(words)
            if not words:
                continue
            head = os.path.basename(words[0])
            if PYTHON.fullmatch(head) and words[1:3] == ["-m", "pip"]:
                head, words = "pip", words[2:]
            if PIP.fullmatch(head) and words[1:2] == ["install"]:
                problem = _check_pip(words[2:], level)
                if problem:
                    report(words, problem)
            elif head == "npm" and words[1:2] == ["ci"]:
                locked = True
            elif head == "npm" and words[1:2] and words[1] in ("install", "i", "add"):
                _, packages = _arguments(words[2:], set())
                packages = [word for word in packages if not _is_path(word)]
                local.update(_npm_name(word) for word in packages)
                loose = [word for word in packages if not NPM_EXACT.fullmatch(word)]
                if level == HASHED or not packages:
                    report(words, "use `npm ci`")
                elif loose:
                    report(words, "no exact version: " + ", ".join(loose))
            elif head == "npx":
                options, others = _arguments(words[1:], NPX_VALUE_OPTIONS)
                if not others or "--no-install" in options or "--no" in options or locked:
                    continue
                if _npm_name(others[0]) in local:
                    continue  # the npm install before it is the line to judge
                if level == HASHED:
                    report(words, "use `npm ci` before `npx`")
                elif not NPM_EXACT.fullmatch(others[0]):
                    report(words, f"no exact version: {others[0]}")
    return findings


def check_workflow(name, text):
    """The findings of one workflow file, from its text."""
    workflow = yaml.safe_load(text)
    if not isinstance(workflow, dict):
        return []
    findings = []
    for job_name, job in (workflow.get("jobs") or {}).items():
        if not isinstance(job, dict):
            continue
        scripts = [step["run"] for step in job.get("steps") or []
                   if isinstance(step, dict) and isinstance(step.get("run"), str)]
        if scripts:
            level, why = job_level(workflow, job)
            findings += check_job(name, job_name, level, why, scripts)
    return findings


def check_repo(repo):
    directory = os.path.join(repo, ".github", "workflows")
    findings = []
    for name in sorted(os.listdir(directory)):
        if name.endswith((".yml", ".yaml")):
            with open(os.path.join(directory, name), encoding="utf-8") as stream:
                findings += check_workflow(name, stream.read())
    return findings


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--repo", default=".", help="the repository root (default: .)")
    parser.add_argument("--strict", action="store_true",
                        help="exit with status 1 when the report has a line")
    args = parser.parse_args(argv)
    findings = check_repo(args.repo)
    for finding in findings:
        print(f".github/workflows/{finding.workflow}: job `{finding.job}` ({finding.level}): "
              f"`{finding.command}`: {finding.problem}")
    print(f"{len(findings)} install(s) do not follow the rule", file=sys.stderr)
    return 1 if findings and args.strict else 0


if __name__ == "__main__":
    sys.exit(main())
