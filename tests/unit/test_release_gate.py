"""release-gate.yml tests a `dev` push and releases it (docs/RELEASE.md).

What a release needs is the jobs of that one file: each test job calls a
reusable workflow, and the tag job needs all of them. These tests hold that
shape, and the retry and volume rules of the Flatpak builder jobs.
"""

import pathlib

import yaml

REPO = pathlib.Path(__file__).resolve().parents[2]
WORKFLOWS = REPO / ".github" / "workflows"
GATE = WORKFLOWS / "release-gate.yml"
TESTS = ["python-test.yml", "go-test.yml", "e2e.yml",
         "recipe-compliance.yml", "validate-flatpak.yml",
         "fisherman-vm.yml", "fisherman-custom-mounts.yml", "tui.yml"]


def load(path):
    doc = yaml.safe_load(path.read_text(encoding="utf-8"))
    # YAML 1.1 reads the key `on` as the boolean true.
    doc["on"] = doc.pop(True, doc.get("on"))
    return doc


def _called():
    jobs = load(GATE)["jobs"]
    return {name: job["uses"].rsplit("/", 1)[-1]
            for name, job in jobs.items() if "uses" in job}


def test_the_gate_calls_every_release_test():
    assert sorted(_called().values()) == sorted(TESTS)


def test_the_tag_needs_every_test_to_succeed():
    """`force` is the only way past a test, and it is a manual input.

    Falsification: drop a job from `needs` or its result from `if:`.
    """
    tag = load(GATE)["jobs"]["tag"]
    assert sorted(tag["needs"]) == sorted(_called())
    for name in _called():
        assert f"needs.{name}.result == 'success'" in tag["if"]
    assert "inputs.force" in tag["if"]


def test_a_called_workflow_does_not_also_run_on_the_dev_push():
    for name in TESTS:
        on = load(WORKFLOWS / name)["on"]
        assert "workflow_call" in on, name
        assert "push" not in on, f"{name} would run twice on each push to dev"


def test_no_called_workflow_takes_the_callers_name_as_its_group():
    """In a called workflow `github.workflow` is the caller's name, so two of
    them would share one group and cancel each other."""
    for name in TESTS:
        group = load(WORKFLOWS / name).get("concurrency", {}).get("group", "")
        assert "github.workflow" not in group, name


def test_a_release_run_is_never_cancelled_by_a_newer_push():
    gate = load(GATE)
    assert gate["on"]["push"] == {"branches": ["dev"]}
    assert gate["concurrency"] == {"group": "release-gate",
                                   "cancel-in-progress": False}


def test_release_doc_names_this_test():
    text = (REPO / "docs" / "RELEASE.md").read_text(encoding="utf-8")
    assert "tests/unit/test_release_gate.py" in text


def _builder_steps(path):
    workflow = yaml.safe_load(path.read_text(encoding="utf-8"))
    for name, job in workflow["jobs"].items():
        steps = job.get("steps", [])
        for index, step in enumerate(steps):
            # The retry step carries an `if:`; it is the second half of a pair.
            if "if" not in step and str(step.get("uses", "")).startswith(
                    "flatpak/flatpak-github-actions/flatpak-builder@"):
                yield name, steps, index


def test_every_flatpak_builder_step_is_retried_once():
    """The builder container fails now and then with "Failed to update
    org.gnome.Sdk: Invalid cross-device link" (dev run 43596692490: it kept
    every later dev commit from being released). Each builder step carries an id
    and continue-on-error, and the next step runs the same build again when
    the first failed.

    Falsification: delete a retry step or its `if:` and this test fails.
    """
    found = 0
    for path in (WORKFLOWS / "flatpak.yml", WORKFLOWS / "publish-oci.yml"):
        for job, steps, index in _builder_steps(path):
            first, second = steps[index], steps[index + 1]
            where = f"{path.name}:{job}"
            assert first.get("continue-on-error") is True and first.get("id"), where
            assert second["uses"] == first["uses"], where
            assert second["if"] == f"steps.{first['id']}.outcome == 'failure'", where
            for key in ("arch", "bundle", "manifest-path", "upload-artifact"):
                assert second["with"].get(key) == first["with"].get(key), (where, key)
            found += 1
    assert found == 6, "flatpak.yml has three builder jobs and publish-oci.yml three"


def test_publish_oci_selects_the_matching_digest_pinned_builder():
    workflow = load(WORKFLOWS / "publish-oci.yml")
    builders = {
        "build-oci-gnome": (
            "gnome-51",
            "ghcr.io/flathub-infra/flatpak-github-actions:gnome-51@sha256:",
        ),
        "build-oci-kde": (
            "kde-6.11",
            "ghcr.io/flathub-infra/flatpak-github-actions:kde-6.11@sha256:",
        ),
        "build-oci-freedesktop": (
            "freedesktop-25.08",
            "ghcr.io/flathub-infra/flatpak-github-actions:freedesktop-25.08@sha256:",
        ),
    }
    for job_name, (image_tag, image_prefix) in builders.items():
        job = workflow["jobs"][job_name]
        assert job["if"] == f"startsWith(inputs.flatpak-builder-image, '{image_tag}@sha256:')"
        assert job["container"]["image"].startswith(image_prefix)

    publish = workflow["jobs"]["publish"]
    assert publish["needs"] == [*builders, "pantheon-startup"]
    assert "!cancelled()" in publish["if"]
    for job_name, (image_tag, _) in builders.items():
        assert (f"(startsWith(inputs.flatpak-builder-image, '{image_tag}@sha256:') && "
                f"needs['{job_name}'].result == 'success')") in publish["if"]


def test_every_flatpak_builder_container_keeps_its_runtimes_off_the_overlay():
    """The image ships its runtimes in /var/lib/flatpak. Updating them in place
    renames directories of an overlay lower layer, which fails with "Invalid
    cross-device link" (run 43632904864 failed twice in one job, so a retry
    alone does not cure it). A volume at that path is populated from the image
    and sits on the host's filesystem.

    Falsification: delete a `volumes:` entry and this test fails.
    """
    for path in (WORKFLOWS / "flatpak.yml", WORKFLOWS / "publish-oci.yml"):
        workflow = yaml.safe_load(path.read_text(encoding="utf-8"))
        for name, job in workflow["jobs"].items():
            uses_builder = any(str(s.get("uses", "")).startswith("flatpak/flatpak-github-actions/flatpak-builder@")
                               for s in job.get("steps", []))
            if uses_builder:
                assert "/var/lib/flatpak" in job["container"].get("volumes", []), f"{path.name}:{name}"
