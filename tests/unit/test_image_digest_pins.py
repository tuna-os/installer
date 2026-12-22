"""The required CI workflow checks registry image references for digest pins."""

import json
import re
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
WORKFLOW = REPO / ".github" / "workflows" / "python-test.yml"
TEKTON = REPO / ".tekton"
# The images that the on-demand pilots share with the workflows, by the
# registry path that keeps a digest (quay.io does not, for Fedora).
SHARED_IMAGE = re.compile(
    r"image:\s*[\"']?(?P<ref>[\w./-]*/(?:flatpak-github-actions|fedora)(?![\w./-])[^\s\"']*)")
PINNED = re.compile(
    r"(?:ghcr\.io/flathub-infra/flatpak-github-actions|registry\.fedoraproject\.org/fedora)"
    r":[\w.-]+@sha256:[0-9a-f]{64}")


def shared_images(paths):
    """(file:line, reference) of each shared image that an image: line names."""
    return [
        (f"{path.name}:{number}", match["ref"])
        for path in sorted(paths)
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1)
        if (match := SHARED_IMAGE.search(line))
    ]


def tekton_files():
    return [p for p in TEKTON.rglob("*") if p.suffix in (".yaml", ".yml")]


def test_python_tests_fetch_and_run_pinned_image_digest_checker():
    workflow = WORKFLOW.read_text(encoding="utf-8")
    match = re.search(
        r"      - name: Check registry image digest pins\n"
        r"        run: \|\n(?P<run>(?:          .*\n)+)",
        workflow,
    )
    assert match
    run = match.group("run")

    assert re.search(
        r"https://raw\.githubusercontent\.com/tuna-os/\.github/[0-9a-f]{40}/"
        r"scripts/check-image-digest-pins\.py",
        run,
    )
    assert "python3 check-image-digest-pins.py --extra shared/ci/frontends.json" in run


def test_workflows_do_not_pin_fedora_digests_on_quay():
    pinned = re.compile(r"quay\.io/fedora/fedora:[\w.-]+@sha256:")
    offenders = [
        f"{path.name}:{number}"
        for path in sorted(WORKFLOW.parent.glob("*.yml"))
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1)
        if pinned.search(line)
    ]
    assert not offenders, (
        "quay.io deletes a Fedora nightly's digest when the tag moves, so the job "
        "fails at container start; registry.fedoraproject.org/fedora keeps it. "
        f"Change: {', '.join(offenders)}"
    )


def test_tekton_pins_the_shared_images_by_digest():
    images = shared_images(tekton_files())
    assert images
    offenders = [f"{where} {ref}" for where, ref in images if not PINNED.fullmatch(ref)]
    assert not offenders, f"pin by digest, as the workflows do: {', '.join(offenders)}"


def test_tekton_names_the_digests_that_the_workflows_name():
    in_workflows = {
        ref for _, ref in shared_images(
            [WORKFLOW.parent / "publish-oci.yml", WORKFLOW.parent / "e2e.yml"])
    }
    stale = [f"{where} {ref}" for where, ref in shared_images(tekton_files())
             if ref not in in_workflows]
    assert not stale, f"not in publish-oci.yml or e2e.yml: {', '.join(stale)}"


def test_renovate_reads_each_shared_image_in_tekton():
    config = json.loads((REPO / "renovate.json").read_text(encoding="utf-8"))
    managers = [
        ([re.compile(p.strip("/")) for p in m["managerFilePatterns"]],
         [re.compile(s.replace("(?<", "(?P<")) for s in m["matchStrings"]])
        for m in config["customManagers"]
        if m["customType"] == "regex" and m["datasourceTemplate"] == "docker"
    ]
    for path in tekton_files():
        name = path.relative_to(REPO).as_posix()
        found = [
            f"{m['depName']}:{m['currentValue']}@{m['currentDigest']}"
            for files, strings in managers if any(f.search(name) for f in files)
            for string in strings
            for m in string.finditer(path.read_text(encoding="utf-8"))
        ]
        assert sorted(found) == sorted(ref for _, ref in shared_images([path])), name
