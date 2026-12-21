"""A change in shared/ runs every frontend's own tests.

Each frontend has tests that read fixtures in shared/ (the catalog, the
account groups, the probe, the progress cases, the branding). The workflows
that run those tests each listed some of the shared directories and missed
others, so a fixture could change and only the GNOME suite would read it.
The rule is now uniform: each per-frontend test workflow runs on
`shared/**`.

The workflows keep their path filters. A workflow with no filter must be in
REQUIRED_CHECKS (tests/unit/test_promote_gate.py), and none of these is a
required check.

Pull requests run most of these checks on the tuna-os cluster (.tekton/),
where the clone step's FILTERS env holds one "NAME GLOB..." line per filter.
Each such filter is the workflow's push filter plus its own .tekton file.
A workflow in GITHUB_PULL_REQUESTS runs pull requests on GitHub with its
push filter.
"""

import os
import unittest

import yaml

ROOT = os.path.join(os.path.dirname(__file__), "..", "..")
WORKFLOWS = os.path.join(ROOT, ".github", "workflows")
TEKTON = os.path.join(ROOT, ".tekton")
# The workflows that run one frontend's tests or its capture harness.
PER_FRONTEND = [
    "screenshots-gnome.yml",
    "screenshots-kde.yml",
    "screenshots-cosmic.yml",
    "screenshots-niri.yml",
    "screenshots-xfce.yml",
    "screenshots-pantheon.yml",
    "ci-niri.yml",
    "cargo-test-cosmic.yml",
]


# The workflow, and the .tekton filters (file, filter name) that run it on a
# pull request.
PULL_REQUEST_FILTERS = {
    "screenshots-gnome.yml": [("screenshots.yaml", "gnome")],
    "screenshots-kde.yml": [("screenshots.yaml", "kde")],
    "screenshots-cosmic.yml": [("screenshots.yaml", "cosmic")],
    "screenshots-niri.yml": [("screenshots.yaml", "niri")],
    "screenshots-xfce.yml": [("screenshots.yaml", "xfce")],
    "screenshots-pantheon.yml": [("screenshots.yaml", "pantheon")],
    "ci-niri.yml": [("lint.yaml", "niri")],
    "cargo-test-cosmic.yml": [("cosmic.yaml", "cosmic")],
    # No push filter to compare: a push to dev always validates.
    "validate-flatpak.yml": [],
    "actionlint.yml": [("lint.yaml", "actionlint")],
}


# Pull requests that run on GitHub, with the workflow's push filter.
GITHUB_PULL_REQUESTS = ["ci-niri.yml"]


def tekton_filters(name):
    """{filter name: [glob, ...]} from the FILTERS env of .tekton/<name>."""
    with open(os.path.join(TEKTON, name), encoding="utf-8") as stream:
        doc = yaml.safe_load(stream)
    filters = {}
    for task in doc["spec"]["pipelineSpec"]["tasks"]:
        for step in task["taskSpec"]["steps"]:
            for env in step.get("env", []):
                if env["name"] == "FILTERS":
                    for line in env["value"].splitlines():
                        if line.strip():
                            key, *globs = line.split()
                            filters[key] = globs
    return filters


def triggers(name):
    with open(os.path.join(WORKFLOWS, name), encoding="utf-8") as stream:
        doc = yaml.safe_load(stream)
    return doc.get("on") or doc.get(True)  # PyYAML reads the key `on` as True


class SharedPathFilterTest(unittest.TestCase):
    def test_cosmic_tekton_jobs_build_with_accessibility_patch(self):
        expected = {
            "screenshots.yaml": [
                "cargo build --config native/cargo-patch.toml --release",
                "cargo test --config native/cargo-patch.toml --release --locked",
                "tests/atspi-dump.py",
                "--require-child",
            ],
            "cosmic.yaml": [
                "tini -s -- cargo test --config native/cargo-patch.toml -- --nocapture",
                "tini -s -- cargo test --config native/cargo-patch.toml -- --nocapture flow_",
            ],
            "e2e.yaml": [
                "tini -s -- cargo test --config native/cargo-patch.toml --release -- --ignored"
            ],
            "recipe.yaml": [
                "cargo test --config native/cargo-patch.toml --locked recipe_compliance"
            ],
        }
        for name, snippets in expected.items():
            with self.subTest(tekton=name):
                with open(os.path.join(TEKTON, name), encoding="utf-8") as stream:
                    content = stream.read()
                for snippet in snippets:
                    self.assertIn(snippet, content)

    def test_each_frontend_test_workflow_runs_on_a_change_in_shared(self):
        for name in PER_FRONTEND:
            with self.subTest(workflow=name):
                paths = triggers(name)["push"]["paths"]
                self.assertIn("shared/**", paths)
                # One rule, not a list of contract directories to forget.
                self.assertEqual([p for p in paths if p.startswith("shared/")], ["shared/**"])
                self.assertIn(f".github/workflows/{name}", paths)

    def test_pull_requests_run_on_the_cluster_only(self):
        for name in PULL_REQUEST_FILTERS:
            if name in GITHUB_PULL_REQUESTS:
                continue
            with self.subTest(workflow=name):
                self.assertNotIn("pull_request", triggers(name))

    def test_a_github_pull_request_uses_the_push_filter(self):
        for name in GITHUB_PULL_REQUESTS:
            with self.subTest(workflow=name):
                on = triggers(name)
                self.assertEqual(on["pull_request"]["paths"], on["push"]["paths"])

    def test_a_pull_request_and_a_push_use_the_same_filter(self):
        for name, filters in PULL_REQUEST_FILTERS.items():
            for tekton, key in filters:
                with self.subTest(workflow=name, tekton=tekton, filter=key):
                    self.assertEqual(
                        tekton_filters(tekton)[key],
                        triggers(name)["push"]["paths"] + [f".tekton/{tekton}"],
                    )

    def test_the_xfce_suite_runs_when_one_of_its_tests_changes(self):
        # screenshots-xfce.yml is the workflow that runs frontends/xfce/tests.
        self.assertIn("frontends/xfce/tests/**", triggers("screenshots-xfce.yml")["push"]["paths"])


if __name__ == "__main__":
    unittest.main()
