"""What the Rune GNOME Flatpak has of the shipped one besides what all drop-ins have
(test_rune_frontends.py): the Devel app id, and the files a live ISO may take from it."""

import importlib.util
import json
import pathlib

import pytest

ROOT = pathlib.Path(__file__).resolve().parents[2]
RUNE = ROOT / "gnome-rune"
FLATPAK = RUNE / "flatpak"
APP_ID = "org.bootcinstaller.Installer"
DEVEL_ID = f"{APP_ID}.Devel"


def manifest(app_id):
    return json.loads((FLATPAK / f"{app_id}.json").read_text(encoding="utf-8"))


def commands(app_id):
    return "\n".join(c for m in manifest(app_id)["modules"] if isinstance(m, dict)
                     for c in m["build-commands"])


def generator():
    spec = importlib.util.spec_from_file_location("rune_devel", FLATPAK / "generate-devel.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_devel_is_generated_from_production():
    committed = (FLATPAK / f"{DEVEL_ID}.json").read_text(encoding="utf-8")
    assert committed == generator().generated(), "run: python3 gnome-rune/flatpak/generate-devel.py"


def test_devel_differs_only_in_id_permissions_and_assets():
    production, devel = manifest(APP_ID), manifest(DEVEL_ID)
    assert devel["app-id"] == DEVEL_ID
    assert devel["command"] == production["command"]
    assert "--allow=devel" in devel["finish-args"]
    assert "--allow=devel" not in production["finish-args"]
    [app_id] = [a for a in devel["finish-args"] if a.startswith("--env=BOOTC_APP_ID=")]
    assert app_id == f"--env=BOOTC_APP_ID={DEVEL_ID}"
    assert devel["modules"][:-1] == production["modules"]
    for path in (f"/app/share/applications/{DEVEL_ID}.desktop",
                 f"/app/share/icons/hicolor/scalable/apps/{DEVEL_ID}.svg"):
        assert path in commands(DEVEL_ID)
    for command in devel["modules"][-1]["build-commands"]:
        assert (RUNE / command.split()[2]).is_file(), command


@pytest.mark.parametrize("path", [
    "/app/share/bootc-installer/recipe.json",
    "/app/share/bootc-installer/images.json",
    f"/app/share/polkit-1/actions/{APP_ID}.policy",
])
def test_it_has_the_files_of_the_shipped_one(path):
    assert path in commands(APP_ID)


# The switch deletes data/; until then gnome-rune/data/ holds copies, which must not drift.
@pytest.mark.parametrize("copy, shipped", [
    (f"{DEVEL_ID}.desktop", f"data/{DEVEL_ID}.desktop"),
    (f"{DEVEL_ID}.svg", f"data/icons/hicolor/scalable/apps/{DEVEL_ID}.svg"),
    (f"{APP_ID}.policy", f"data/polkit/{APP_ID}.policy"),
])
def test_the_copies_match_the_shipped_files(copy, shipped):
    if not (ROOT / shipped).exists():
        pytest.skip("the shipped frontend is gone")
    assert (RUNE / "data" / copy).read_bytes() == (ROOT / shipped).read_bytes()
