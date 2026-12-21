"""The Flatpak manifest ships what the code imports at run time."""

import json
import pathlib
import re

MANIFEST = (pathlib.Path(__file__).resolve().parent.parent
            / "flatpak" / "org.tunaos.InstallerPantheon.json")
GRANITE_MANIFEST = MANIFEST.with_name("granite-7.json")
ROOT = pathlib.Path(__file__).resolve().parents[3]


def _module(name):
    for module in json.loads(MANIFEST.read_text())["modules"]:
        if isinstance(module, dict) and module["name"] == name:
            return module
    raise AssertionError("no module " + name)


def test_qrcode_is_a_pinned_module():
    # pages_run.qr_available() hides the QR button without `qrcode`.
    module = _module("python3-qrcode")
    (source,) = module["sources"]
    assert source["url"].startswith("https://files.pythonhosted.org/")
    assert re.fullmatch(r"[0-9a-f]{64}", source["sha256"])
    assert "--no-index" in module["build-commands"][0]


def test_qrcode_builds_before_the_app():
    names = [m if isinstance(m, str) else m["name"]
             for m in json.loads(MANIFEST.read_text())["modules"]]
    assert names.index("python3-qrcode") < names.index("tuna-installer-pantheon")


def test_granite_typelib_uses_soname_without_library_path_workaround():
    module = json.loads(GRANITE_MANIFEST.read_text())
    patches = [source for source in module["sources"]
               if source.get("type") == "patch"]

    assert len(patches) == 1
    patch = GRANITE_MANIFEST.with_name(patches[0]["path"]).read_text()
    assert "-            '@PLAINNAME@'," in patch
    assert "+            'libgranite-7.so.7'," in patch
    assert "LD_LIBRARY_PATH" not in MANIFEST.read_text()


def test_flatpak_ci_starts_the_built_app_on_the_welcome_page():
    workflow = (ROOT / ".github" / "workflows" / "publish-oci.yml").read_text()

    assert "Smoke-test Pantheon Flatpak startup" in workflow
    assert 'flatpak install --system --noninteractive --bundle' in workflow
    assert 'env -u LD_LIBRARY_PATH flatpak run --system "$APP_ID"' in workflow
    assert 'grep -Fx "page=try-or-install" "$stamp"' in workflow
