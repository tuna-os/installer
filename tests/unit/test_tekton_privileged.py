"""A measured pilot: the privileged lanes also run on the tuna-os cluster.

e2e.yml, flatpak.yml and flatpak-frontends.yml run on GitHub-hosted runners
for every pull request, and they keep doing so: those are the required
checks. .tekton/ (e2e.yaml, flatpak.yaml, flatpak-frontends.yaml) runs the
same jobs as non-required PipelineRuns, privileged pods with /dev/kvm for
the boot tests, to measure what they cost on the cluster. They run only on
demand (a `/pilot-<name>` pull-request comment), never on every pull
request: the cluster's queue made them slower than GitHub. These tests keep
the two sides in step: each GitHub job has its task on the cluster, and a
frontend's filter on the cluster is the one its workflow applies.
"""

import json
import os
import re
import unittest

import yaml

ROOT = os.path.join(os.path.dirname(__file__), "..", "..")
WORKFLOWS = os.path.join(ROOT, ".github", "workflows")
TEKTON = os.path.join(ROOT, ".tekton")


def load(*parts):
    with open(os.path.join(ROOT, *parts), encoding="utf-8") as stream:
        return yaml.safe_load(stream)


def triggers(doc):
    return doc.get("on") or doc.get(True)  # PyYAML reads the key `on` as True


def tasks(name):
    return {t["name"]: t for t in load(".tekton", name)["spec"]["pipelineSpec"]["tasks"]}


def steps(task):
    return {s["name"]: s for s in task["taskSpec"]["steps"]}


class OnDemandTest(unittest.TestCase):
    def test_the_pilots_run_only_on_a_comment(self):
        for name in ("e2e", "flatpak", "flatpak-frontends"):
            with self.subTest(pilot=name):
                annotations = load(".tekton", f"{name}.yaml")["metadata"]["annotations"]
                self.assertNotIn("pipelinesascode.tekton.dev/on-event", annotations)
                pattern = re.compile(annotations["pipelinesascode.tekton.dev/on-comment"])
                self.assertTrue(pattern.search(f"/pilot-{name}"))
                self.assertTrue(pattern.search("/pilot-all"))
                self.assertFalse(pattern.search("/retest"))


class E2ETest(unittest.TestCase):
    def test_each_e2e_frontend_job_has_a_task_with_both_layers(self):
        jobs = load(".github", "workflows", "e2e.yml")["jobs"]
        frontends = jobs["install"]["strategy"]["matrix"]["frontend"]
        self.assertEqual(sorted(j for j in jobs if j not in ("gate", "install")), sorted(frontends))
        on_cluster = tasks("e2e.yaml")
        self.assertEqual(sorted(on_cluster), sorted(f"e2e-{f}" for f in frontends))
        for f in frontends:
            with self.subTest(frontend=f):
                self.assertEqual(list(steps(on_cluster[f"e2e-{f}"])), ["clone", "frontend", "install"])

    def test_cheap_gate_precedes_frontends_and_install_matrix_is_bounded(self):
        jobs = load(".github", "workflows", "e2e.yml")["jobs"]
        self.assertEqual(jobs["gate"]["name"], "E2E gate")
        for frontend in jobs["install"]["strategy"]["matrix"]["frontend"]:
            with self.subTest(frontend=frontend):
                needs = jobs[frontend]["needs"]
                self.assertIn("gate", needs if isinstance(needs, list) else [needs])

        install_needs = jobs["install"]["needs"]
        self.assertIn("gate", install_needs if isinstance(install_needs, list) else [install_needs])
        strategy = jobs["install"]["strategy"]
        self.assertLessEqual(strategy["max-parallel"], 6)
        # On a dev push each install result is a separate release check, so
        # one failure must not cancel the others.
        self.assertEqual(strategy["fail-fast"], "${{ github.event_name == 'pull_request' }}")

    def test_gate_checks_each_e2e_script_syntax_separately(self):
        jobs = load(".github", "workflows", "e2e.yml")["jobs"]
        run = next(
            step["run"] for step in jobs["gate"]["steps"]
            if step.get("name") == "validate shared E2E inputs and scripts"
        )
        syntax_checks = [
            line.strip().removeprefix("bash -n ")
            for line in run.splitlines()
            if line.strip().startswith("bash -n ")
        ]
        self.assertEqual(syntax_checks, [
            "shared/e2e/setup.sh",
            "shared/e2e/fisherman-shim.sh",
            "shared/e2e/vm-install.sh",
        ])

    def test_the_boot_step_gets_kvm(self):
        for name, task in tasks("e2e.yaml").items():
            with self.subTest(task=name):
                install = steps(task)["install"]
                self.assertEqual(install["computeResources"]["limits"]["devices.kubevirt.io/kvm"], "1")

    def test_only_the_steps_that_need_it_are_privileged(self):
        for file in ("e2e.yaml", "flatpak.yaml", "flatpak-frontends.yaml"):
            for name, task in tasks(file).items():
                for step in task["taskSpec"]["steps"]:
                    with self.subTest(file=file, task=name, step=step["name"]):
                        privileged = step.get("securityContext", {}).get("privileged", False)
                        self.assertEqual(privileged, step["name"] not in ("clone", "results"))


class FlatpakTest(unittest.TestCase):
    def test_github_keeps_every_pull_request_job(self):
        """A pilot: the cluster runs beside GitHub, never instead of it."""
        for name in ("e2e.yml", "flatpak.yml", "flatpak-frontends.yml"):
            with self.subTest(workflow=name):
                doc = load(".github", "workflows", name)
                self.assertIn("pull_request", triggers(doc))
                for job_name, job in doc["jobs"].items():
                    self.assertNotIn("pull_request", str(job.get("if", "")), job_name)

    def test_the_cluster_builds_both_x86_64_manifests(self):
        on_cluster = tasks("flatpak.yaml")
        self.assertEqual(sorted(on_cluster), ["devel", "production"])
        self.assertIn("flatpak/org.bootcinstaller.Installer.json", steps(on_cluster["production"])["build"]["script"])
        self.assertIn("branding", steps(on_cluster["production"]))
        self.assertIn("flatpak/org.bootcinstaller.Installer.Devel.json", steps(on_cluster["devel"])["build"]["script"])


class FlatpakFrontendsTest(unittest.TestCase):
    def setUp(self):
        with open(os.path.join(ROOT, "shared", "ci", "frontends.json"), encoding="utf-8") as stream:
            self.rows = json.load(stream)
        self.names = [n for n in self.rows if n != "gnome"]

    def test_each_frontend_builds_its_manifest_when_its_filter_matches(self):
        on_cluster = tasks("flatpak-frontends.yaml")
        self.assertEqual(sorted(on_cluster), sorted(["changes"] + self.names))
        for n in self.names:
            with self.subTest(frontend=n):
                task = on_cluster[n]
                self.assertEqual(task["when"][0]["input"], f"$(tasks.changes.results.{n})")
                self.assertIn(self.rows[n]["manifest-path"], steps(task)["build"]["script"])

    def test_the_filters_are_the_changes_job_regex(self):
        """Each glob list matches exactly the paths the workflow's regex does."""
        run = load(".github", "workflows", "flatpak-frontends.yml")["jobs"]["changes"]["steps"][-1]["run"]
        py_shared = re.search(r"py_shared='([^']*)'", run).group(1)
        pattern = re.search(r'grep -qE "\^\((.*)\)"', run).group(1)
        env = steps(tasks("flatpak-frontends.yaml")["changes"])["clone"]["env"]
        filters = {}
        for line in next(e["value"] for e in env if e["name"] == "FILTERS").splitlines():
            if line.strip():
                key, *globs = line.split()
                filters[key] = globs
        samples = [
            "frontends/{n}/src/main.rs", "frontends/{n}/flatpak/x.json", "frontends/other/x",
            "shared/account/groups.json", "shared/branding/x", "shared/recipe/x", "shared/flatpak/go.json",
            "shared/python/bootc_shared/_data.py", "shared/progress/dry-run-transcript.ndjson",
            "shared/progress/other.json", "shared/companion/form.html", "shared/catalog/x", "fisherman", "fisherman/x",
            "shared/ci/frontends.json", "shared/ci/frontend_table.py", "shared/ci/other.py",
            ".github/workflows/flatpak-frontends.yml", ".github/workflows/publish-flatpak.yml",
            ".github/workflows/publish-oci.yml", ".github/workflows/e2e.yml", "README.md",
        ]
        for n in self.names:
            extra = py_shared if n in ("xfce", "pantheon") else ""
            regex = re.compile("^(" + pattern.replace("${extra}", extra).replace("$n", n) + ")")
            globs = [g for g in filters[n] if g != ".tekton/flatpak-frontends.yaml"]
            for sample in samples:
                path = sample.format(n=n)
                with self.subTest(frontend=n, path=path):
                    # The clone script's [[ $f == $p ]]: `*` also matches `/`.
                    by_glob = any(re.fullmatch(re.escape(g).replace(r"\*\*", ".*").replace(r"\*", ".*"), path)
                                  for g in globs)
                    self.assertEqual(by_glob, bool(regex.match(path)))


if __name__ == "__main__":
    unittest.main()
