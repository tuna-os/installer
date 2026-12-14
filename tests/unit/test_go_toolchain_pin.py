"""Renovate has to see the Go toolchain that every Flatpak compiles with.

shared/flatpak/go.json names one Go archive per architecture by URL and
sha256, and all six manifests list that file. fisherman, which every
frontend runs as root, is compiled with it. Renovate has no built-in manager
for a Flatpak manifest, so without a custom one nothing proposes the next Go
patch release and the pin stays where it was last set by hand: it sat on
go1.26.1 for eight months while the line moved forward.

These tests hold renovate.json to the file: every archive is found, with the
checksum that belongs to it, and each one has a datasource that can supply
the next checksum.
"""
from __future__ import annotations

import json
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parents[2]
GO_MODULE = ROOT / "shared" / "flatpak" / "go.json"
RENOVATE = ROOT / "renovate.json"

GO_ARCHIVE = re.compile(
    r"^https://go\.dev/dl/go(?P<version>\d+\.\d+\.\d+)\.linux-(?P<arch>[a-z0-9]+)\.tar\.gz$"
)


def archives():
    """(arch, version, sha256) of every source in the go module."""
    found = set()
    for source in json.loads(GO_MODULE.read_text(encoding="utf-8"))["sources"]:
        match = GO_ARCHIVE.match(source["url"])
        assert match, f"not a go.dev Linux archive: {source['url']}"
        found.add((match["arch"], match["version"], source["sha256"]))
    return found


def renovate():
    return json.loads(RENOVATE.read_text(encoding="utf-8"))


def manager():
    managers = [
        m for m in renovate()["customManagers"]
        if any("flatpak/go" in p for p in m["managerFilePatterns"])
    ]
    assert len(managers) == 1, managers
    return managers[0]


def test_the_manager_reads_the_go_module_file():
    # Renovate file patterns between slashes are regular expressions.
    patterns = [p.strip("/") for p in manager()["managerFilePatterns"]]
    assert any(re.search(p, GO_MODULE.relative_to(ROOT).as_posix()) for p in patterns)


def test_renovate_finds_every_archive_with_its_checksum():
    found = set()
    for pattern in manager()["matchStrings"]:
        # Renovate regexes are JavaScript; this one uses only syntax that
        # Python reads the same way, apart from the group names.
        regex = re.compile(pattern.replace("(?<", "(?P<"))
        for match in regex.finditer(GO_MODULE.read_text(encoding="utf-8")):
            found.add((match["arch"], match["currentValue"], match["currentDigest"]))
    assert found == archives()
    assert found, "the go module has no archive"


def test_each_architecture_has_a_datasource_for_its_own_checksum():
    config = manager()
    datasources = renovate()["customDatasources"]
    for arch, _, _ in archives():
        # {{{arch}}} is the Handlebars form of the regex group of that name.
        name = config["datasourceTemplate"].replace("{{{arch}}}", arch)
        assert name.startswith("custom."), name
        source = datasources[name.removeprefix("custom.")]
        assert source["defaultRegistryUrlTemplate"].startswith("https://go.dev/dl/")
        (transform,) = source["transformTemplates"]
        # The amd64 checksum under the arm64 URL would fail the build of
        # every Flatpak, on the pull request that Renovate opens.
        assert f'arch = "{arch}"' in transform, (arch, transform)
        assert '"digest"' in transform and "sha256" in transform


def test_both_archives_are_one_version_and_move_in_one_pull_request():
    assert len({version for _, version, _ in archives()}) == 1, archives()
    names = sorted(
        manager()["depNameTemplate"].replace("{{{arch}}}", arch) for arch, _, _ in archives()
    )
    rules = [r for r in renovate()["packageRules"]
             if sorted(r.get("matchPackageNames", [])) == names]
    assert len(rules) == 1, (names, rules)
    assert rules[0]["groupName"]
    # Without this, a pin on a supported older line is only ever offered
    # the newest line, never its own next patch release.
    assert rules[0]["separateMinorPatch"] is True
