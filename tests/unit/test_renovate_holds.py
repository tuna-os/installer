"""Renovate holds the updates that it cannot finish by itself (#887).

A hold is a packageRules entry with ``enabled: false``. Its description says
why, so that the person who reads it knows when to remove it.
"""

import json
import re
import tomllib
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
PATCH = REPO / "frontends" / "cosmic" / "web" / "cargo-patch.toml"


def _config():
    return json.loads((REPO / "renovate.json").read_text(encoding="utf-8"))


def _holds(manager):
    return [
        rule
        for rule in _config()["packageRules"]
        if rule.get("enabled") is False and rule.get("matchManagers") == [manager]
    ]


def test_cosmic_cargo_updates_are_held():
    # Renovate locks without native/cargo-patch.toml and does not regenerate
    # flatpak/cargo-sources.json.
    (rule,) = _holds("cargo")
    assert rule["matchFileNames"] == ["frontends/cosmic/**"]
    assert "cargo-patch.toml" in rule["description"]
    assert "cargo-sources.json" in rule["description"]
    # Without -p, cargo update moves the whole lockfile, libcosmic included.
    assert "cargo update --config native/cargo-patch.toml -p " in rule["description"]


def test_security_alerts_get_past_the_holds():
    # A package rule with enabled: false also drops a security update, unless
    # vulnerabilityAlerts forces enabled: true.
    assert _config()["vulnerabilityAlerts"]["enabled"] is True


def test_every_wasm_fork_pin_is_held():
    # Renovate does not write CARRIED.md, which must name each pin.
    (rule,) = _holds("custom.regex")
    (pattern,) = rule["matchPackageNames"]
    assert pattern.startswith("/") and pattern.endswith("/")
    patch = tomllib.loads(PATCH.read_text(encoding="utf-8"))["patch"]
    forks = {spec["git"] for crates in patch.values() for spec in crates.values()}
    assert forks
    for fork in forks:
        assert re.search(pattern[1:-1], fork), fork
    assert not re.search(pattern[1:-1], "https://github.com/tuna-os/fisherman")
    assert "CARRIED.md" in rule["description"]
