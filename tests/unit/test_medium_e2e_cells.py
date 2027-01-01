"""shared/ci/medium_e2e_cells.py: the tunaOS medium cells of medium-e2e.yml."""

import os
import sys
import unittest

import yaml

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(REPO, "shared", "ci"))
import medium_e2e_cells as m  # noqa: E402

WORKFLOW = os.path.join(REPO, ".github", "workflows", "medium-e2e.yml")


def pr(*paths):
    return m.select(list(paths), event="pull_request", fisherman_in_tree=False)


class CellsTest(unittest.TestCase):
    def test_a_frontend_change_runs_its_own_cell_only(self):
        out = pr("frontends/kde/src/main.cpp")
        self.assertEqual([d for d in m.NATIVE if out[d]], ["kde"])
        self.assertFalse(out["daemon"])
        self.assertFalse(out["gnome"])

    def test_a_change_outside_the_flatpak_inputs_runs_nothing(self):
        out = pr("docs/RELEASE.md", "bootc_installer/main.py", "shared/walkthrough/aggregate.py")
        self.assertFalse(any(out.values()))

    def test_a_shared_flatpak_input_runs_every_native_cell(self):
        for path in ("shared/flatpak/go.json", "shared/recipe/schema.json", "shared/ci/frontends.json",
                     ".github/workflows/medium-e2e.yml"):
            with self.subTest(path=path):
                out = pr(path)
                self.assertTrue(all(out[d] for d in m.NATIVE))
                self.assertFalse(out["daemon"])

    def test_the_shared_python_package_runs_xfce(self):
        out = pr("shared/python/bootc_shared/progress.py")
        self.assertEqual([d for d in m.NATIVE if out[d]], ["xfce"])

    def test_a_fisherman_change_runs_every_cell_with_its_daemon_and_gnome(self):
        for path in ("fisherman", "fisherman/fisherman/cmd/fishermand/main.go"):
            with self.subTest(path=path):
                out = pr(path)
                self.assertTrue(all(out[d] for d in m.NATIVE))
                self.assertTrue(out["daemon"])
                self.assertTrue(out["gnome"])
        self.assertFalse(pr("fishermanx/README.md")["daemon"])

    def test_the_nightly_takes_the_daemon_only_when_it_is_in_the_tree(self):
        gitlink = m.select([], event="schedule", fisherman_in_tree=False)
        self.assertTrue(all(gitlink[d] for d in m.NATIVE))
        self.assertFalse(gitlink["daemon"] or gitlink["gnome"])
        in_tree = m.select([], event="schedule", fisherman_in_tree=True)
        self.assertTrue(in_tree["daemon"] and in_tree["gnome"])


class WorkflowTest(unittest.TestCase):
    def setUp(self):
        with open(WORKFLOW, encoding="utf-8") as fh:
            self.doc = yaml.safe_load(fh)
        self.on = self.doc.get("on") or self.doc.get(True)

    def test_a_dev_push_does_not_start_it(self):
        # promote.yml reads every check run on a dev commit: a run per push
        # would make this e2e a promotion gate. It is not one yet.
        self.assertNotIn("push", self.on)

    def test_each_call_names_the_same_tunaos_commit_twice(self):
        for name, job in self.doc["jobs"].items():
            if "uses" not in job:
                continue
            with self.subTest(job=name):
                ref = job["uses"].rsplit("@", 1)[1]
                self.assertRegex(ref, r"^[0-9a-f]{40}$")
                self.assertEqual(job["with"]["tunaos_ref"], ref)
                self.assertTrue(job["uses"].startswith("tuna-os/tunaOS/.github/workflows/image-installer.yml@"))
                self.assertFalse(job["with"].get("publish", False))

    def test_a_fork_pull_request_does_not_run(self):
        cond = self.doc["jobs"]["cells"]["if"]
        self.assertIn("head.repo.full_name == github.repository", cond)


if __name__ == "__main__":
    unittest.main()
