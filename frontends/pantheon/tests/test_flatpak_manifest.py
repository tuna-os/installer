"""The Flatpak manifest ships what the code imports at run time."""

import json
import pathlib
import re

MANIFEST = (pathlib.Path(__file__).resolve().parent.parent
            / "flatpak" / "org.tunaos.InstallerPantheon.json")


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


def test_granite_typelib_names_the_soname():
    # Granite's meson passes the full file name (libgranite-7.so.7.9.0) to
    # g-ir-compiler. /app/lib is not a default library directory, so the
    # Flatpak could not dlopen that name and the app died on import. The
    # module recompiles the typelib against the soname, which ld.so.cache has.
    granite = json.loads((MANIFEST.parent / "granite-7.json").read_text())
    (command,) = granite["post-install"]
    assert "--shared-library=libgranite-7.so.7 " in command
    assert command.endswith("/app/share/gir-1.0/Granite-7.0.gir")
