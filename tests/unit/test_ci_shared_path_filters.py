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
    def test_cosmic_jobs_build_with_accessibility_patch(self):
        tekton = os.path.join(ROOT, ".tekton")
        paths = [
            os.path.join(WORKFLOWS, "cargo-test-cosmic.yml"),
            os.path.join(WORKFLOWS, "screenshots-cosmic.yml"),
            os.path.join(WORKFLOWS, "e2e.yml"),
            os.path.join(WORKFLOWS, "recipe-compliance.yml"),
            os.path.join(tekton, "e2e.yaml"),
        ]
        for path in paths:
            with self.subTest(path=path):
                with open(path, encoding="utf-8") as stream:
                    self.assertIn("--config native/cargo-patch.toml", stream.read())

        with open(paths[1], encoding="utf-8") as stream:
            text = stream.read()
        self.assertIn("--require-child", text)
        self.assertIn("--require-names", text)

    def test_cosmic_accessibility_test_uses_the_main_lockfile(self):
        # The patch crate has no Cargo.lock of its own. Built by its manifest
        # path it would resolve (and run) whatever libcosmic HEAD is that day.
        workflow = os.path.join(WORKFLOWS, "cargo-test-cosmic.yml")
        with open(workflow, encoding="utf-8") as stream:
            text = stream.read()
        self.assertIn(
            "cargo test --config native/cargo-patch.toml --locked "
            "-p iced_winit --lib a11y",
            text,
        )
        self.assertNotIn("--manifest-path patches/", text)

    def test_cosmic_coverage_uses_accessibility_patch(self):
        justfile = os.path.join(ROOT, "frontends", "cosmic", "justfile")
        with open(justfile, encoding="utf-8") as stream:
            self.assertIn(
                "cargo llvm-cov --config native/cargo-patch.toml --locked",
                stream.read(),
            )

    def test_cosmic_shell_wires_accessibility_tree_updates(self):
        shell_path = os.path.join(
            ROOT, "frontends", "cosmic", "patches", "iced_winit", "src", "lib.rs"
        )
        with open(shell_path, encoding="utf-8") as stream:
            shell = stream.read()

        draw_end = shell.index("interface.draw(")
        tree_send = shell.index(".start_send(Control::AccessibilityTree(", draw_end)
        self.assertLess(draw_end, tree_send)
        self.assertIn("if a11y_enabled", shell[draw_end:tree_send])

        tree_control = shell.index("Control::AccessibilityTree(id, tree, focused) =>")
        enabled_control = shell.index(
            "Control::AccessibilityEnabled(event) =>", tree_control
        )
        self.assertIn("build_tree_update", shell[tree_control:enabled_control])
        self.assertIn(
            "adapter.update_if_active(|| update)",
            shell[tree_control:enabled_control],
        )

        enabled_event = shell.index("Event::AccessibilityEnabled(enabled) =>")
        next_event = shell.index("Event::PlatformSpecific(e) =>", enabled_event)
        self.assertIn("a11y_enabled = enabled", shell[enabled_event:next_event])
        self.assertIn(
            "window.raw.request_redraw()", shell[enabled_event:next_event]
        )

    def test_cosmic_shell_publishes_focus_changes(self):
        shell_path = os.path.join(
            ROOT, "frontends", "cosmic", "patches", "iced_winit", "src", "lib.rs"
        )
        with open(shell_path, encoding="utf-8") as stream:
            shell = stream.read()

        # The focus of the drawn frame goes out with its tree.
        draw = shell.index("interface.draw(")
        draw_end = shell.index("draw_span.finish()", draw)
        self.assertIn("a11y::focused_node_id(", shell[draw:draw_end])

        # An input event that moves only the focus still causes a draw.
        idle = shell.index("Event::AboutToWait => {", draw_end)
        idle_end = shell.index("interact_span.finish()", idle)
        self.assertIn("focused != window.a11y_focus", shell[idle:idle_end])

        # Tab moves the focus with a widget operation, not with an event.
        operation = shell.index("Action::Widget(operation) => {")
        operation_end = shell.index("Action::Image(action)", operation)
        self.assertIn(
            "window.raw.request_redraw()", shell[operation:operation_end]
        )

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
