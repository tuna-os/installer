"""shared/ci/frontends.json — the one table the publish path reads.

publish-flatpak.yml used to exist five times, once per frontend, and the
copies differed in six values. Those values are now rows of
shared/ci/frontends.json, and one publish-flatpak.yml takes the frontend's
name. Nothing can run that workflow here, so these tests hold the parts a
wrong edit would break without a red check: the table against the manifests
it names, the script that turns a row into job outputs, and the callers
against the table.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
import unittest

import yaml

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
sys.path.insert(0, os.path.join(REPO, "shared", "ci"))

import frontend_table as ft  # noqa: E402
import published_freshness as pf  # noqa: E402

WORKFLOWS = os.path.join(REPO, ".github", "workflows")
# flathub-infra/flatpak-github-actions names its images <family>-<version>.
IMAGE_FAMILY = {
    "org.gnome.Platform": "gnome",
    "org.kde.Platform": "kde",
    "org.freedesktop.Platform": "freedesktop",
}


BUILDER = "ghcr.io/flathub-infra/flatpak-github-actions"


def workflow(name):
    with open(os.path.join(WORKFLOWS, name), encoding="utf-8") as stream:
        return stream.read()


class TableTest(unittest.TestCase):
    def setUp(self):
        self.table = ft.load()

    def test_the_six_frontends_in_the_order_the_other_scripts_use(self):
        self.assertEqual(list(self.table), ["gnome", "kde", "cosmic", "niri", "xfce", "pantheon"])
        self.assertEqual(pf.FRONTENDS, tuple(self.table))
        self.assertEqual(pf.APP_IDS, {n: row["app-id"] for n, row in self.table.items()})

    def test_each_row_matches_the_manifest_it_names(self):
        for name, row in self.table.items():
            with self.subTest(frontend=name):
                path = os.path.join(REPO, row["manifest-path"])
                self.assertTrue(os.path.isfile(path), row["manifest-path"])
                with open(path, encoding="utf-8") as stream:
                    manifest = json.load(stream)
                self.assertEqual(manifest.get("app-id") or manifest.get("id"), row["app-id"])
                # The builder image must carry the SDK of the manifest's
                # runtime, or the build fails after the promotion.
                family = IMAGE_FAMILY[manifest["runtime"]]
                tag, _, digest = row["flatpak-builder-image"].partition("@")
                self.assertEqual(tag, f"{family}-{manifest['runtime-version']}")
                self.assertRegex(digest, r"\Asha256:[0-9a-f]{64}\Z")

    def test_each_row_names_the_image_that_publish_oci_runs(self):
        # GitHub cannot take the pinned image from an expression and still let
        # the digest check read it, so publish-oci.yml repeats the reference.
        images = re.findall(rf"^      image: {re.escape(BUILDER)}:(\S+)$",
                            workflow("publish-oci.yml"), re.MULTILINE)
        self.assertEqual(sorted(images),
                         sorted({row["flatpak-builder-image"] for row in self.table.values()}))

    def test_renovate_finds_the_image_of_every_row(self):
        with open(os.path.join(REPO, "renovate.json"), encoding="utf-8") as stream:
            config = json.load(stream)
        managers = [m for m in config["customManagers"]
                    if m["managerFilePatterns"] == ["/^shared/ci/frontends\\.json$/"]]
        self.assertEqual(len(managers), 1)
        manager = managers[0]
        self.assertEqual((manager["datasourceTemplate"], manager["depNameTemplate"]),
                         ("docker", BUILDER))
        with open(ft.TABLE, encoding="utf-8") as stream:
            text = stream.read()
        found = [f"{m['currentValue']}@{m['currentDigest']}"
                 for pattern in manager["matchStrings"]
                 for m in re.finditer(pattern.replace("(?<", "(?P<"), text)]
        self.assertEqual(found, [row["flatpak-builder-image"] for row in self.table.values()])

        # The table and the workflows move in one pull request (the test above
        # needs them equal), and a person merges it: the registry gives a
        # digest no release time, so no cooldown can hold it.
        rules = [r for r in config["packageRules"] if BUILDER in r.get("matchPackageNames", [])]
        merged = {key: value for rule in rules for key, value in rule.items()}
        self.assertEqual(merged["groupName"], "Flatpak build containers")
        self.assertIs(merged["automerge"], False)
        self.assertEqual(merged["minimumReleaseAgeBehaviour"], "timestamp-optional")
        self.assertNotIn("matchManagers", merged)

    def test_a_manifest_that_builds_from_the_submodule_gets_it_checked_out(self):
        # Every manifest builds fisherman from the submodule (GNOME from
        # ../fisherman, the others through shared/flatpak/fisherman.json),
        # so a row that does not check it out builds from an empty directory.
        import flatpak_manifest
        submodule = os.path.join(REPO, "fisherman")
        for name, row in self.table.items():
            with self.subTest(frontend=name):
                paths = flatpak_manifest.local_paths(os.path.join(REPO, row["manifest-path"]))
                uses = any(kind == "dir" and target == submodule for _m, kind, target in paths)
                self.assertTrue(uses, f"{name} does not build fisherman from the submodule")
                self.assertEqual(row["checkout-submodules"], uses)

    def test_only_gnome_moves_the_unqualified_latest_tags(self):
        # `latest` is GNOME's historical alias. A second frontend with it
        # would overwrite the image that existing live ISOs pull.
        self.assertEqual([n for n, row in self.table.items() if row["also-latest"]], ["gnome"])


class OutputsTest(unittest.TestCase):
    def test_a_row_becomes_one_output_per_column(self):
        self.assertEqual(
            ft.render_outputs(ft.row_for("gnome", ft.load())),
            "app-id=org.bootcinstaller.Installer\n"
            "manifest-path=flatpak/org.bootcinstaller.Installer.json\n"
            f"flatpak-builder-image={ft.load()['gnome']['flatpak-builder-image']}\n"
            "checkout-submodules=true\n"
            "also-latest=true\n")
        self.assertEqual(
            ft.render_outputs(ft.row_for("cosmic", ft.load())),
            "app-id=org.tunaos.InstallerCosmic\n"
            "manifest-path=frontends/cosmic/flatpak/org.tunaos.InstallerCosmic.json\n"
            f"flatpak-builder-image={ft.load()['cosmic']['flatpak-builder-image']}\n"
            "checkout-submodules=true\n"
            "also-latest=false\n")

    def test_main_appends_to_github_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = os.path.join(tmp, "out")
            with open(out, "w", encoding="utf-8") as stream:
                stream.write("earlier=1\n")
            self.assertEqual(ft.main(["--frontend", "kde", "--github-output", out]), 0)
            with open(out, encoding="utf-8") as stream:
                text = stream.read()
        self.assertTrue(text.startswith("earlier=1\napp-id=org.tunaos.InstallerKde\n"))
        self.assertRegex(text, r"(?m)^flatpak-builder-image=kde-6\.11@sha256:[0-9a-f]{64}$")

    def test_an_unknown_frontend_fails_and_writes_nothing(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = os.path.join(tmp, "out")
            self.assertEqual(ft.main(["--frontend", "plasma", "--github-output", out]), 1)
            self.assertFalse(os.path.exists(out))
        self.assertEqual(ft.main(["--frontend", ""]), 1)

    def test_a_broken_row_fails(self):
        good = ft.load()["kde"]
        broken = [
            {k: v for k, v in good.items() if k != "also-latest"},   # a column is missing
            {**good, "extra": 1},                                    # a column nobody reads
            {**good, "also-latest": "false"},                        # a string is truthy in bash
            {**good, "checkout-submodules": 0},
            {**good, "app-id": ""},
            {**good, "manifest-path": "a\nalso-latest=true"},        # would inject an output
            {**good, "flatpak-builder-image": "kde-6.11"},           # a tag can move
            {**good, "flatpak-builder-image": "kde-6.11@sha256:" + "a" * 63},
            {**good, "flatpak-builder-image": "kde-6.11@sha256:" + "A" * 64},
            {**good, "flatpak-builder-image": "@sha256:" + "a" * 64},
        ]
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "frontends.json")
            for row in broken:
                with open(path, "w", encoding="utf-8") as stream:
                    json.dump({"kde": row}, stream)
                with self.subTest(row=row):
                    self.assertRaises(ft.TableError, ft.load, path)
                    self.assertEqual(ft.main(["--frontend", "kde", "--table", path]), 1)


class WorkflowsTest(unittest.TestCase):
    def setUp(self):
        self.names = list(ft.load())

    def test_there_is_one_publish_workflow(self):
        found = sorted(f for f in os.listdir(WORKFLOWS) if f.startswith("publish-flatpak"))
        self.assertEqual(found, ["publish-flatpak.yml"])

    def test_the_manual_dispatch_offers_the_frontends_of_the_table(self):
        options = re.findall(r"^        options: \[(.*)\]$", workflow("publish-flatpak.yml"), re.MULTILINE)
        self.assertEqual([o.split(", ") for o in options], [self.names])

    def test_the_workflow_passes_each_column_to_publish_oci(self):
        text = workflow("publish-flatpak.yml")
        self.assertIn("shared/ci/frontend_table.py --frontend \"$FRONTEND\"", text)
        self.assertIn("      frontend: ${{ inputs.frontend }}\n", text)
        for column, kind in ft.COLUMNS.items():
            with self.subTest(column=column):
                self.assertIn(f"      {column}: ${{{{ steps.row.outputs.{column} }}}}\n", text)
                value = f"needs.resolve.outputs.{column}"
                # A job output is a string. `'false'` as a string is truthy,
                # so a boolean input needs the comparison.
                passed = f"${{{{ {value} == 'true' }}}}" if kind is bool else f"${{{{ {value} }}}}"
                self.assertIn(f"      {column}: {passed}\n", text)
        # The inputs of publish-oci.yml that have no default are all passed.
        oci = workflow("publish-oci.yml")
        required = re.findall(r"^      ([\w-]+):\n(?:        description: .*\n)?        required: true$",
                              oci, re.MULTILINE)
        self.assertEqual(sorted(required),
                         ["app-id", "flatpak-builder-image", "frontend", "manifest-path"])

    def test_release_publishes_each_frontend_of_the_table_in_full(self):
        text = workflow("release.yml")
        for name in self.names:
            with self.subTest(frontend=name):
                # No `publish:` or `archs:` here: the release takes the
                # defaults of publish-flatpak.yml, publish=true on both
                # architectures.
                self.assertIn(
                    f"  publish-{name}:\n"
                    f"    name: Publish ({name})\n"
                    f"    needs: [guard, release]\n"
                    f"    if: needs.guard.outputs.{name} == 'true'\n"
                    f"    permissions:\n"
                    f"      contents: write\n"
                    f"      packages: write\n"
                    f"    uses: $/.github/workflows/publish-flatpak.yml\n"
                    f"    with:\n"
                    f"      frontend: {name}\n"
                    f"    secrets:\n"
                    f"      FLATPAK_INDEX_DEPLOY_KEY: ${{{{ secrets.FLATPAK_INDEX_DEPLOY_KEY }}}}\n", text)
        self.assertEqual(text.count("uses: $/.github/workflows/publish-flatpak.yml"), len(self.names))
        defaults = workflow("publish-flatpak.yml").split("  workflow_dispatch:")[0]
        self.assertRegex(defaults, r"      publish:\n(?:.*\n){3}        default: true\n")
        self.assertIn("        default: '[\"x86_64\", \"aarch64\"]'\n", defaults)

    def test_a_publish_runs_only_on_prod_or_a_tag(self):
        # The manual dispatch offers every branch. This runs the guard with
        # the refs a run can have, so the rule holds and not only its text.
        jobs = yaml.safe_load(workflow("publish-flatpak.yml"))["jobs"]
        guard = jobs["resolve"]["steps"][0]
        self.assertEqual(jobs["publish"]["needs"], "resolve")
        # publish=false builds only, on every ref: pull requests use it.
        self.assertEqual(guard["if"], "inputs.publish")
        self.assertEqual(guard["env"], {"REF": "${{ github.ref }}"})
        refs = {
            "refs/heads/prod": True,
            "refs/tags/v3.0.9": True,
            "refs/heads/dev": False,
            "refs/heads/feature": False,
            "refs/heads/prod-next": False,
            "refs/heads/release/prod": False,
            "refs/tags/latest-stable": False,
            "refs/pull/7/merge": False,
        }
        for ref, publishes in refs.items():
            with self.subTest(ref=ref):
                done = subprocess.run(["bash", "-c", guard["run"]], capture_output=True,
                                      env={"PATH": os.environ["PATH"], "REF": ref}, check=False)
                self.assertEqual(done.returncode == 0, publishes, done.stdout.decode())

    def test_the_pull_request_build_never_publishes(self):
        text = workflow("flatpak-frontends.yml")
        calls = re.findall(r"    uses: \$/\.github/workflows/publish-flatpak\.yml\n"
                           r"    with:\n      frontend: (\w+)\n      publish: (\w+)\n", text)
        self.assertEqual(calls, [(n, "false") for n in self.names if n != "gnome"])
        self.assertEqual(text.count("publish-flatpak.yml\n"), len(calls))


if __name__ == "__main__":
    unittest.main()
