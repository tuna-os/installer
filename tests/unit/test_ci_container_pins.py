"""Every container image in CI workflows stays pinned by digest (#427).

docs/RELEASE.md (Action pinning) states: "Container images stay pinned by
digest." A bare tag such as `quay.io/fedora/fedora:45` or
`ghcr.io/flathub-infra/flatpak-github-actions:gnome-50` can move upstream
between runs with no commit in this repository.

These tests hold every workflow container (`job.container`, `job.container.image`,
and `uses: docker://...`) to a `@sha256:<64 hex>` digest (or to the
`publish-oci.yml` input checked by `shared/ci/frontend_table.py`), keep the
shared GNOME builder and Fedora 45 digests consistent across workflows, and
verify that `renovate.json` sets `minimumReleaseAgeBehaviour: timestamp-optional`
after the `github-actions` cooldown rule so GHCR/Quay digest PRs are not held
forever without a release timestamp.
"""
from __future__ import annotations

import json
import pathlib
import re
import sys

import yaml

ROOT = pathlib.Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github" / "workflows"
RENOVATE = ROOT / "renovate.json"
sys.path.insert(0, str(ROOT / "shared" / "ci"))
import frontend_table as ft  # noqa: E402

DIGEST_PINNED = re.compile(r"^[^@\s]+@sha256:[0-9a-f]{64}$")


def _workflow_docs():
    files = sorted(WORKFLOWS.glob("*.yml")) + sorted(WORKFLOWS.glob("*.yaml"))
    return [(path.name, yaml.safe_load(path.read_text(encoding="utf-8"))) for path in files]


def _container_refs(doc):
    """Yield (job_id, kind, image_ref) for every container or docker:// step."""
    for job_id, job in (doc.get("jobs") or {}).items():
        container = job.get("container")
        if isinstance(container, str):
            yield job_id, "container", container
        elif isinstance(container, dict) and "image" in container:
            yield job_id, "container.image", str(container["image"])
        for step in job.get("steps") or []:
            uses = step.get("uses", "")
            if isinstance(uses, str) and uses.startswith("docker://"):
                yield job_id, "docker-step", uses.removeprefix("docker://")


def test_every_workflow_container_image_is_pinned_by_digest():
    found = []
    for name, doc in _workflow_docs():
        for job_id, kind, ref in _container_refs(doc):
            found.append((name, job_id, kind, ref))
            if name == "publish-oci.yml" and job_id == "build-oci":
                # publish-oci.yml appends inputs.flatpak-builder-image, which
                # frontend_table.load() enforces to carry @sha256:<64 hex>.
                assert ref == (
                    "ghcr.io/flathub-infra/flatpak-github-actions:"
                    "${{ inputs.flatpak-builder-image }}"
                )
                continue
            assert DIGEST_PINNED.match(ref), (
                f"{name}:{job_id} ({kind}) is not pinned by @sha256 digest: {ref!r}"
            )
    assert len(found) >= 9, f"expected >= 9 container sites, saw {len(found)}"


def test_flatpak_yml_matches_the_gnome_row_in_frontends_json():
    gnome_image = ft.load()["gnome"]["flatpak-builder-image"]
    expected = f"ghcr.io/flathub-infra/flatpak-github-actions:{gnome_image}"
    doc = yaml.safe_load((WORKFLOWS / "flatpak.yml").read_text(encoding="utf-8"))
    refs = list(_container_refs(doc))
    assert [job_id for job_id, _, _ in refs] == [
        "production",
        "production-aarch64",
        "devel",
    ]
    for job_id, _, ref in refs:
        assert ref == expected, (job_id, ref, expected)


def test_fedora_ci_containers_share_one_digest():
    fedora_refs = {}
    for name, doc in _workflow_docs():
        for job_id, _, ref in _container_refs(doc):
            if ref.startswith("quay.io/fedora/fedora:"):
                fedora_refs[f"{name}:{job_id}"] = ref
    assert set(fedora_refs) == {
        "ci-niri.yml:translations",
        "e2e.yml:kde",
        "recipe-compliance.yml:kde",
        "screenshots-kde.yml:capture",
    }
    assert len(set(fedora_refs.values())) == 1, fedora_refs


def test_renovate_does_not_hold_ghcr_or_quay_digests_without_timestamps():
    config = json.loads(RENOVATE.read_text(encoding="utf-8"))
    rules = config["packageRules"]
    cooldown_indices = [
        i for i, r in enumerate(rules)
        if "github-actions" in r.get("matchManagers", []) and "minimumReleaseAge" in r
    ]
    assert cooldown_indices, "expected github-actions minimumReleaseAge rule"
    cooldown_idx = max(cooldown_indices)

    for repo in (
        "ghcr.io/flathub-infra/flatpak-github-actions",
        "quay.io/fedora/fedora",
    ):
        matching = [
            (i, r) for i, r in enumerate(rules)
            if repo in r.get("matchPackageNames", [])
            and r.get("minimumReleaseAgeBehaviour") == "timestamp-optional"
        ]
        assert len(matching) == 1, (repo, matching)
        idx, _rule = matching[0]
        assert idx > cooldown_idx, (
            f"{repo} timestamp-optional rule ({idx}) must come after "
            f"github-actions minimumReleaseAge rule ({cooldown_idx})"
        )
