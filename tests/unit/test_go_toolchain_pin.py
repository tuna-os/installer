"""Renovate moves the Go toolchain that every Flatpak builds fisherman with.

shared/flatpak/go.json stood at go1.26.1 for eight months because nothing
read it. The custom managers in renovate.json find the version and the
sha256 of each archive, and one custom datasource per architecture gives the
checksum of the new archive. These tests hold the two files together.
"""

import json
import pathlib
import re

REPO = pathlib.Path(__file__).resolve().parents[2]
GO = REPO / "shared" / "flatpak" / "go.json"
CONFIG = json.loads((REPO / "renovate.json").read_text())
ARCHES = {"x86_64": "go-linux-amd64", "aarch64": "go-linux-arm64"}


def _found():
    """{datasource: (version, sha256)} that Renovate reads from go.json."""
    text, found = GO.read_text(), {}
    for manager in CONFIG["customManagers"]:
        if manager["managerFilePatterns"] != ["/^shared/flatpak/go\\.json$/"]:
            continue
        (pattern,) = manager["matchStrings"]
        (match,) = re.finditer(pattern.replace("(?<", "(?P<"), text)
        found[manager["datasourceTemplate"]] = (match["currentValue"], match["currentDigest"])
    return found


def test_renovate_finds_each_archive_with_its_own_checksum():
    expected = {}
    for source in json.loads(GO.read_text())["sources"]:
        (arch,) = source["only-arches"]
        datasource = ARCHES[arch]
        version = re.fullmatch(
            rf"https://go\.dev/dl/go([0-9.]+)\.{datasource[3:]}\.tar\.gz", source["url"])[1]
        expected[f"custom.{datasource}"] = (version, source["sha256"])
    assert _found() == expected
    assert len(expected) == 2


def test_both_architectures_have_one_version():
    assert len({version for version, _ in _found().values()}) == 1


def test_each_datasource_selects_the_checksum_of_its_architecture():
    for name in ARCHES.values():
        datasource = CONFIG["customDatasources"][name]
        assert datasource["defaultRegistryUrlTemplate"] == "https://go.dev/dl/?mode=json&include=all"
        (template,) = datasource["transformTemplates"]
        assert f"'.{name[3:]}.tar.gz'" in template
        assert "'digest'" in template and "sha256" in template


def test_the_two_archives_move_together_and_a_person_merges():
    # go.json is a contract file: its change needs a CHANGELOG.md entry and a
    # new shared/VERSION, which Renovate cannot write.
    (rule,) = [r for r in CONFIG["packageRules"] if r.get("groupName") == "Go toolchain"]
    assert rule["matchDatasources"] == [f"custom.{name}" for name in ARCHES.values()]
    assert rule["separateMinorPatch"] is True
    assert rule["automerge"] is False
