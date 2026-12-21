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

Pull requests run these checks on GitHub with the workflow's push filter
(hybrid CI: light PR checks on GitHub, 2026-12-21). From 2026-12-19 to
2026-12-21 they ran on the tuna-os cluster (.tekton/) instead.
"""

import os
import unittest

import yaml

ROOT = os.path.join(os.path.dirname(__file__), "..", "..")
WORKFLOWS = os.path.join(ROOT, ".github", "workflows")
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


# Pull requests that run on GitHub, with the workflow's push filter.
GITHUB_PULL_REQUESTS = PER_FRONTEND + ["actionlint.yml"]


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

    def test_a_github_pull_request_uses_the_push_filter(self):
        for name in GITHUB_PULL_REQUESTS:
            with self.subTest(workflow=name):
                on = triggers(name)
                self.assertEqual(on["pull_request"]["paths"], on["push"]["paths"])

    def test_the_xfce_suite_runs_when_one_of_its_tests_changes(self):
        # screenshots-xfce.yml is the workflow that runs frontends/xfce/tests.
        self.assertIn("frontends/xfce/tests/**", triggers("screenshots-xfce.yml")["push"]["paths"])


if __name__ == "__main__":
    unittest.main()
