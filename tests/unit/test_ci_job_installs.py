"""shared/ci/job_installs.py: what a workflow job installs from PyPI and npm.

`pip install pytest` in a `run:` step takes the newest upload of that name
when the job runs. The script reports each install that does not follow the
level of its job: a job that holds a write permission or a secret installs
from a file with hashes, each other job names an exact version.

These tests give the script small workflows and hold the two levels, the
shell forms that the workflows of this repository use, and the report-only
exit status. One test prints the report of the real workflows as warnings.
They also hold frontends/niri/tests/gui/requirements.txt to the form that
`pip install --require-hashes` needs.
"""

import contextlib
import io
import os
import re
import sys
import tempfile
import textwrap
import unittest
import warnings

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(REPO, "shared", "ci"))
import job_installs as ji  # noqa: E402

NIRI_REQUIREMENTS = os.path.join(REPO, "frontends", "niri", "tests", "gui", "requirements.txt")


def workflow(run, permissions="permissions:\n  contents: read\n", job_extra=""):
    """A workflow with one job, `build`, that has one `run:` step."""
    return (
        "on: push\n"
        + permissions
        + "jobs:\n  build:\n    runs-on: ubuntu-24.04\n"
        + textwrap.indent(textwrap.dedent(job_extra), "    ")
        + "    steps:\n      - run: |\n"
        + textwrap.indent(textwrap.dedent(run), "          "))


def problems(text):
    return [(finding.level, finding.command, finding.problem)
            for finding in ji.check_workflow("w.yml", text)]


class JobLevelTest(unittest.TestCase):
    def level(self, text):
        parsed = ji.yaml.safe_load(text)
        return ji.job_level(parsed, parsed["jobs"]["build"])

    def test_a_read_only_job_with_no_secret_is_exact(self):
        self.assertEqual(self.level(workflow("true\n")), (ji.EXACT, ""))
        self.assertEqual(self.level(workflow("true\n", permissions="permissions: {}\n"))[0],
                         ji.EXACT)
        self.assertEqual(self.level(workflow("true\n", permissions="permissions: read-all\n"))[0],
                         ji.EXACT)

    def test_github_token_is_not_a_secret_of_the_job(self):
        text = workflow("true\n", job_extra="env:\n  GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}\n")
        self.assertEqual(self.level(text)[0], ji.EXACT)

    def test_a_write_permission_makes_the_job_hashed(self):
        own = workflow("true\n", job_extra="permissions:\n  contents: write\n")
        inherited = workflow("true\n", permissions="permissions:\n  packages: write\n")
        everything = workflow("true\n", permissions="permissions: write-all\n")
        for text in (own, inherited, everything):
            with self.subTest(text=text):
                self.assertEqual(self.level(text)[0], ji.HASHED)

    def test_the_permissions_of_the_job_replace_those_of_the_workflow(self):
        text = workflow("true\n", permissions="permissions:\n  contents: write\n",
                        job_extra="permissions:\n  contents: read\n")
        self.assertEqual(self.level(text)[0], ji.EXACT)

    def test_a_secret_makes_the_job_hashed_and_the_reason_names_it(self):
        in_job = workflow("true\n", job_extra="env:\n  KEY: ${{ secrets.DEPLOY_KEY }}\n")
        in_workflow = workflow("true\n").replace(
            "jobs:\n", "env:\n  KEY: ${{ secrets.DEPLOY_KEY }}\njobs:\n")
        for text in (in_job, in_workflow):
            with self.subTest(text=text):
                level, why = self.level(text)
                self.assertEqual(level, ji.HASHED)
                self.assertIn("DEPLOY_KEY", why)

    def test_a_job_with_no_permissions_key_is_hashed(self):
        self.assertEqual(self.level(workflow("true\n", permissions=""))[0], ji.HASHED)


class CommandsTest(unittest.TestCase):
    def test_a_script_is_split_into_its_commands(self):
        script = ("sudo apt-get update -qq && pip install a==1 \\\n  b==2\n"
                  "pip3 install c 2>/dev/null || true\n"
                  "echo done > out.txt; npm ci\n")
        self.assertEqual(list(ji.commands(script)), [
            ["sudo", "apt-get", "update", "-qq"],
            ["pip", "install", "a==1", "b==2"],
            ["pip3", "install", "c"],
            ["true"],
            ["echo", "done"],
            ["npm", "ci"],
        ])

    def test_a_quoted_requirement_keeps_its_comparison(self):
        self.assertEqual(list(ji.commands('pip install "a>=1"\n')), [["pip", "install", "a>=1"]])

    def test_a_line_with_an_open_quote_has_no_command(self):
        self.assertEqual(list(ji.commands("print('it's')\npip install a\n")),
                         [["pip", "install", "a"]])


class ExactLevelTest(unittest.TestCase):
    def test_a_name_with_no_version_is_reported(self):
        self.assertEqual(problems(workflow("pip install --quiet pytest pyyaml==6.0.2\n")), [
            (ji.EXACT, "pip install --quiet pytest pyyaml==6.0.2", "no exact version: pytest")])

    def test_a_range_is_not_an_exact_version(self):
        for requirement in ("pytest>=9", "pytest~=9.2", "pytest==9.*", "$PACKAGE"):
            with self.subTest(requirement=requirement):
                self.assertEqual(len(problems(workflow(f"pip install '{requirement}'\n"))), 1)

    def test_exact_versions_files_and_paths_pass(self):
        run = """\
            pip install pytest==9.2.0 'coverage[toml]==7.18.0'
            python3 -m pip install -r requirements.txt
            pip install --target out -e .
            sudo PIP_NO_CACHE_DIR=1 pip3 install ./dist/tool.whl
            npm ci
            npm install --no-save playwright@1.56.1 @scope/tool@2.0.0-rc.1
            npx playwright install --with-deps chromium
            npx --no-install eslint .
            npx prettier@3.6.2 --check .
        """
        self.assertEqual(problems(workflow(run)), [])

    def test_each_form_of_pip_is_read(self):
        for command in ("pip install a", "pip3 install a", "python -m pip install a",
                        "python3 -m pip install a", "sudo pip install a",
                        "pip3 install a 2>/dev/null || true", "true && pip install a"):
            with self.subTest(command=command):
                self.assertEqual([problem for _, _, problem in problems(workflow(command + "\n"))],
                                 ["no exact version: a"])

    def test_npm_with_no_exact_version_is_reported(self):
        run = "npm install\nnpm install left-pad\nnpm i tool@^2\nnpx cowsay hello\n"
        self.assertEqual([problem for _, _, problem in problems(workflow(run))], [
            "use `npm ci`", "no exact version: left-pad", "no exact version: tool@^2",
            "no exact version: cowsay"])

    def test_other_commands_are_not_installs(self):
        run = "pip --version\npip download a\nnpm run build\npipx run a\necho pip install a\n"
        self.assertEqual(problems(workflow(run)), [])


class HashedLevelTest(unittest.TestCase):
    SECRET = "env:\n  KEY: ${{ secrets.DEPLOY_KEY }}\n"

    def test_only_hash_checked_installs_pass(self):
        run = "pip install --quiet --require-hashes -r requirements.txt\nnpm ci\nnpx tool\n"
        self.assertEqual(problems(workflow(run, job_extra=self.SECRET)), [])

    def test_an_exact_version_is_not_enough(self):
        run = """\
            pip install pytest==9.2.0
            pip install -r requirements.txt
            pip install --require-hashes -r requirements.txt extra==1.0
            npm install --no-save playwright@1.56.1
            npx prettier@3.6.2 --check .
        """
        found = problems(workflow(run, job_extra=self.SECRET))
        self.assertEqual([level for level, _, _ in found], [ji.HASHED] * 5)
        for _, command, problem in found:
            with self.subTest(command=command):
                self.assertIn("DEPLOY_KEY", problem)
        # The npm install is the line to change; the npx after it is its result.
        self.assertEqual(sum("npm ci" in problem for _, _, problem in found), 2)


class ReportTest(unittest.TestCase):
    def run_main(self, files, *args):
        with tempfile.TemporaryDirectory() as repo:
            directory = os.path.join(repo, ".github", "workflows")
            os.makedirs(directory)
            for name, text in files.items():
                with open(os.path.join(directory, name), "w", encoding="utf-8") as stream:
                    stream.write(text)
            out = io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
                status = ji.main(["--repo", repo, *args])
            return status, out.getvalue().splitlines()

    def test_the_report_names_the_file_the_job_and_the_command(self):
        status, lines = self.run_main({"a.yml": workflow("pip install pytest\n"),
                                       "b.yml": workflow("pip install pytest==9.2.0\n"),
                                       "notes.txt": "pip install pytest\n"})
        self.assertEqual(status, 0)
        self.assertEqual(len(lines), 1)
        for part in (".github/workflows/a.yml", "build", "pip install pytest"):
            self.assertIn(part, lines[0])

    def test_strict_fails_only_when_the_report_has_a_line(self):
        loose = {"a.yml": workflow("pip install pytest\n")}
        self.assertEqual(self.run_main(loose, "--strict")[0], 1)
        self.assertEqual(self.run_main({"a.yml": workflow("npm ci\n")}, "--strict")[0], 0)

    def test_it_reports_the_installs_of_this_repository(self):
        """The report of the real workflows. It is a warning, not a failure:
        pytest prints each line in its warnings summary."""
        names = set(os.listdir(os.path.join(REPO, ".github", "workflows")))
        for finding in ji.check_repo(REPO):
            with self.subTest(finding=finding):
                self.assertIn(finding.workflow, names)
                self.assertIn(finding.level, (ji.HASHED, ji.EXACT))
                warnings.warn(f"{finding.workflow}: job `{finding.job}` ({finding.level}): "
                              f"`{finding.command}`: {finding.problem}", stacklevel=1)


class NiriRequirementsTest(unittest.TestCase):
    """`pip install --require-hashes` needs a version and a hash on each entry."""

    def entries(self):
        with open(NIRI_REQUIREMENTS, encoding="utf-8") as stream:
            lines = [line for line in stream.read().replace("\\\n", " ").splitlines()
                     if line.strip() and not line.startswith("#")]
        return [line.split() for line in lines]

    def test_each_entry_has_an_exact_version_and_sha256_hashes(self):
        entries = self.entries()
        self.assertTrue(entries)
        for requirement, *hashes in entries:
            with self.subTest(requirement=requirement):
                self.assertRegex(requirement, r"^[A-Za-z0-9._-]+==[0-9][0-9A-Za-z.]*$")
                self.assertTrue(hashes)
                for value in hashes:
                    self.assertRegex(value, r"^--hash=sha256:[0-9a-f]{64}$")

    def test_it_has_what_capture_screens_imports(self):
        names = {re.sub(r"[-_.]+", "-", requirement.split("==")[0]).lower()
                 for requirement, *_ in self.entries()}
        self.assertLessEqual({"pyqt6", "pyqt6-qt6", "pyqt6-sip", "qrcode"}, names)


class NiriPageWalkInstallTest(unittest.TestCase):
    """The page walk of ci-niri.yml runs on the packages of the hashed file."""

    REQUIREMENTS = "frontends/niri/tests/gui/requirements.txt"

    def setUp(self):
        with open(os.path.join(REPO, ".github", "workflows", "ci-niri.yml"),
                  encoding="utf-8") as stream:
            self.workflow = ji.yaml.safe_load(stream)

    def test_pip_installs_only_from_the_hashed_file(self):
        job = self.workflow["jobs"]["backend"]
        installs = [words for step in job["steps"]
                    for words in ji.commands(step.get("run", ""))
                    if words[:2] == ["pip", "install"]]
        self.assertEqual(installs, [["pip", "install", "--quiet", "--require-hashes",
                                     "-r", "../tests/gui/requirements.txt"]])

    def test_a_version_bump_runs_the_workflow(self):
        # YAML 1.1 reads the key `on` as true.
        events = self.workflow[True]
        for event in ("push", "pull_request"):
            with self.subTest(event=event):
                self.assertIn(self.REQUIREMENTS, events[event]["paths"])


if __name__ == "__main__":
    unittest.main()
