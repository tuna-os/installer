"""Renovate holds the updates that it cannot finish by itself (#887).

A hold is a packageRules entry with ``enabled: false``. Its description says
why, so that the person who reads it knows when to remove it.
"""

import json
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]


def _holds(manager):
    config = json.loads((REPO / "renovate.json").read_text(encoding="utf-8"))
    return [
        rule
        for rule in config["packageRules"]
        if rule.get("enabled") is False and rule.get("matchManagers") == [manager]
    ]


def test_cosmic_cargo_updates_are_held():
    # Renovate locks without native/cargo-patch.toml and does not regenerate
    # flatpak/cargo-sources.json.
    (rule,) = _holds("cargo")
    assert rule["matchFileNames"] == ["frontends/cosmic/**"]
    assert "cargo-patch.toml" in rule["description"]
    assert "cargo-sources.json" in rule["description"]


def test_libcosmic_wasm_pin_is_held():
    # Renovate does not write CARRIED.md, which must name each pin.
    (rule,) = _holds("custom.regex")
    assert rule["matchPackageNames"] == ["https://github.com/tuna-os/libcosmic"]
    assert "CARRIED.md" in rule["description"]
