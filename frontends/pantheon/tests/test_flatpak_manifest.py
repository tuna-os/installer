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
    publish_job = workflow.split("\n  publish:\n", 1)[1]
    assert (
        "needs: [build-oci-gnome, build-oci-kde, "
        "build-oci-freedesktop, pantheon-startup]"
    ) in publish_job
    assert "!cancelled()" in publish_job
    assert "needs['build-oci-gnome'].result == 'success'" in publish_job
    assert "needs['pantheon-startup'].result == 'success'" in publish_job
    assert "needs['pantheon-startup'].result == 'skipped'" in publish_job

    startup_job = (
        workflow.split("  pantheon-startup:\n", 1)[1]
        .split("\n  publish:", 1)[0]
    )
    startup_commands = " ".join(startup_job.replace("\\\n", "").split())

    assert (
        "if: inputs.frontend == 'pantheon' && "
        "contains(fromJSON(inputs.archs), 'x86_64')"
    ) in startup_job
    assert "needs: build-oci-gnome" in startup_job
    assert "runs-on: ubuntu-24.04" in startup_job
    assert "timeout-minutes: 30" in startup_job
    assert "permissions:\n      contents: read" in startup_job
    assert "sudo apt-get install -y -qq flatpak xvfb dbus-x11" in startup_job
    assert "flatpak remote-add --user" in startup_job
    assert 'print("{0}//{1}".format(m["runtime"], m["runtime-version"]))' in startup_job
    assert "flatpak install --user --noninteractive flathub" in startup_job
    assert "flatpak install --user --noninteractive --bundle" in startup_job
    assert "gi.require_version('Granite', '7.0')" in startup_job
    assert "GObject.type_name(Granite.Toast.__gtype__) != 'void'" in startup_job
    assert (
        "timeout --kill-after=5s 20s dbus-run-session -- xvfb-run -a "
        "env -u LD_LIBRARY_PATH flatpak run --user --command=sh "
        "org.tunaos.InstallerPantheon -c"
    ) in startup_commands
    assert '/app/bin/tuna-installer-pantheon &' in startup_job
    assert 'stamp="${XDG_RUNTIME_DIR:?}/tuna-installer-ready"' in startup_job
    assert 'cat "$stamp"' in startup_job
    assert 'grep -Fqx "window=InstallerWindow" "$stamp"' in startup_job
    assert 'grep -Fqx "signal=gtk-map" "$stamp"' in startup_job
    assert 'grep -Fqx "page=try-or-install" "$stamp"' in startup_job
    assert 'if [ "$status" -ne 124 ]; then' in startup_job
    assert "Traceback (most recent call last)" in startup_job
    assert "could not create new GType" in startup_job

    build_job = (
        workflow.split("  build-oci-gnome:\n", 1)[1]
        .split("\n  pantheon-startup:", 1)[0]
    )
    assert "Smoke-test Pantheon Flatpak startup" not in build_job
    assert "if: inputs.frontend == 'pantheon' && matrix.arch == 'x86_64'" in build_job
    assert "bundle-pantheon-x86_64" in build_job
    assert "${{ inputs.app-id }}-x86_64.flatpak" in build_job
    assert "retention-days: 1" in build_job
