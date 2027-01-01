"""The frontends on Rune only draw: words and logic are in shared/wizard, once."""

import json
import pathlib
import re
import tomllib

import pytest
import yaml

ROOT = pathlib.Path(__file__).resolve().parents[2]
FRONTENDS = [
    "cosmic-rune",
    "gnome-rune",
    "kde-rune",
    "niri-rune",
    "pantheon-rune",
    "xfce-rune",
]
# Each desktop's toolkit has a repository of its own.
TOOLKITS = {
    "cosmic-rune": "https://github.com/hanthor/rune-libcosmic",
    "gnome-rune": "https://github.com/hanthor/rune-adwaita",
    "kde-rune": "https://github.com/hanthor/rune-plasma",
    "niri-rune": "https://github.com/hanthor/rune-dux",
    "pantheon-rune": "https://github.com/hanthor/rune-pantheon",
    "xfce-rune": "https://github.com/hanthor/rune-xfce",
}
RUNE = "https://github.com/anomalyco/rune"
# What the toolkits share. GNOME's has it in its own repository.
BASE = "https://github.com/hanthor/rune-desktop"
# The ports whose Flatpak already takes the place of the shipped one: the same app id and
# command (docs/decisions/rune-frontends.md, gate 1). It is not published until the switch.
DROP_IN = {
    "gnome-rune": "flatpak/org.bootcinstaller.Installer.json",
    "cosmic-rune": "frontends/cosmic/flatpak/org.tunaos.InstallerCosmic.json",
    "kde-rune": "frontends/kde/flatpak/org.tunaos.InstallerKde.json",
    "niri-rune": "frontends/niri/flatpak/org.tunaos.InstallerNiri.json",
    "pantheon-rune": "frontends/pantheon/flatpak/org.tunaos.InstallerPantheon.json",
    "xfce-rune": "frontends/xfce/flatpak/org.tunaos.InstallerXfce.json",
}


def code(frontend):
    """What it is built from, without the tests and the comments."""
    files = [f for f in (ROOT / frontend / "src").glob("*.rs") if f.name != "tests.rs"]
    text = "\n".join(f.read_text(encoding="utf-8") for f in files)
    return re.sub(r"//.*", "", text)


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_it_has_no_words_of_its_own(frontend):
    # A sentence in a string: words with blanks between them.
    sentences = re.findall(r'"([A-Z][a-z]+(?: [A-Za-z]+)+[.?!]?)"', code(frontend))
    assert not sentences


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_it_stays_thin(frontend):
    lines = sum(len(f.read_text(encoding="utf-8").splitlines())
                for f in (ROOT / frontend / "src").glob("*.rs") if f.name != "tests.rs")
    assert lines < 700


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_it_starts_nothing(frontend):
    for word in ("Command", "UnixStream", "varlink", "fisherman"):
        assert word not in code(frontend)


def git_dependencies(table, url):
    """Every dependency on a repository, in whichever table of a manifest."""
    for value in table.values():
        if isinstance(value, dict):
            if value.get("git") == url:
                yield value
            else:
                yield from git_dependencies(value, url)


def pin(frontend, url):
    """The one rev its manifest asks for. It must be a full commit id."""
    name = f"{frontend}/Cargo.toml"
    manifest = tomllib.loads((ROOT / name).read_text(encoding="utf-8"))
    revs = {d.get("rev", "") for d in git_dependencies(manifest, url)}
    assert len(revs) == 1, f"{name} must pin one commit of {url}: {revs}"
    [rev] = revs
    assert re.fullmatch(r"[0-9a-f]{40}", rev), f"{name}: not a full rev: {rev!r}"
    return rev


def locked(frontend, url):
    """The commits of a repository in its lock file."""
    lock = tomllib.loads((ROOT / frontend / "Cargo.lock").read_text(encoding="utf-8"))
    return {p["source"].rpartition("#")[2] for p in lock["package"]
            if p.get("source", "").startswith(f"git+{url}?")}


def vendored(frontend, url):
    """The commits of a repository in the sources of its Flatpak."""
    path = ROOT / frontend / "flatpak/cargo-sources.json"
    return {s["commit"] for s in json.loads(path.read_text(encoding="utf-8"))
            if s["type"] == "git" and s["url"] == url}


def test_all_pin_one_rune_commit():
    pins = {f: pin(f, RUNE) for f in FRONTENDS}
    assert len(set(pins.values())) == 1, f"different Rune commits: {pins}"


def test_all_share_one_base_commit():
    commits = {f: locked(f, BASE) for f in FRONTENDS if f != "gnome-rune"}
    assert len(set().union(*commits.values())) == 1, f"different bases: {commits}"
    assert all(commits.values()), f"no base: {commits}"


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_its_lock_has_its_pins(frontend):
    # Two commits of Rune in one lock would be two toolkits that can't share widgets.
    for url in (TOOLKITS[frontend], RUNE):
        assert locked(frontend, url) == {pin(frontend, url)}, url


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_the_flatpak_sources_have_what_is_locked(frontend):
    for url in (TOOLKITS[frontend], RUNE, BASE):
        assert vendored(frontend, url) == locked(frontend, url), url


def flatpak_manifest(frontend):
    # The Devel manifest is generated from this one (test_rune_gnome_flatpak.py).
    [path] = [p for p in (ROOT / frontend / "flatpak").glob("org.*.json")
              if not p.name.endswith(".Devel.json")]
    return path, json.loads(path.read_text(encoding="utf-8"))


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_its_flatpak_is_its_own(frontend):
    path, manifest = flatpak_manifest(frontend)
    app_id = manifest["app-id"]
    package = tomllib.loads((ROOT / frontend / "Cargo.toml").read_text(encoding="utf-8"))
    assert path.name == f"{app_id}.json"
    if frontend not in DROP_IN:
        assert app_id.endswith("Rune")
        assert manifest["command"] == package["package"]["name"]
    assert f"--env=BOOTC_APP_ID={app_id}" in manifest["finish-args"]
    beside = path.parent.parent / "data" if frontend in DROP_IN else path.parent
    assert (beside / f"{app_id}.desktop").is_file()


def test_no_two_flatpaks_share_an_id():
    ids = [flatpak_manifest(f)[1]["app-id"] for f in FRONTENDS if f not in DROP_IN]
    shipped = {json.loads(p.read_text(encoding="utf-8")).get("app-id")
               for p in ROOT.glob("frontends/*/flatpak/org.*.json")}
    assert len(set(ids)) == len(ids) and not shipped & set(ids)


@pytest.mark.parametrize("frontend", sorted(DROP_IN))
def test_its_flatpak_takes_the_place_of_the_shipped_one(frontend):
    old = json.loads((ROOT / DROP_IN[frontend]).read_text(encoding="utf-8"))
    new = flatpak_manifest(frontend)[1]
    assert (new["app-id"], new["command"]) == (old["app-id"], old["command"])
    # Where PyGObject finds typelibs; a port on Rune has none to find.
    needed = {a for a in old["finish-args"] if not a.startswith("--env=GI_TYPELIB_PATH=")}
    assert needed <= set(new["finish-args"])
    assert "../../shared/flatpak/fisherman.json" in new["modules"]
    built = "\n".join(new["modules"][-1]["build-commands"])
    for path in (f"/app/bin/{old['command']}",
                 f"/app/share/applications/{old['app-id']}.desktop",
                 f"/app/share/metainfo/{old['app-id']}.metainfo.xml",
                 f"/app/share/icons/hicolor/scalable/apps/{old['app-id']}.svg"):
        assert path in built


@pytest.mark.parametrize("frontend", sorted(DROP_IN))
def test_its_window_has_the_app_id_of_its_flatpak(frontend):
    # What it goes by where BOOTC_APP_ID is not set.
    app_id = flatpak_manifest(frontend)[1]["app-id"]
    assert f'app_id: "{app_id}"' in code(frontend)


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_its_flatpak_looks_in_the_themes_of_the_host(frontend):
    # The toolkit finds icons through XDG_DATA_DIRS, which in a sandbox lacks the host's.
    finish = flatpak_manifest(frontend)[1]["finish-args"]
    [dirs] = [a.split("=", 2)[2] for a in finish if a.startswith("--env=XDG_DATA_DIRS=")]
    dirs = dirs.split(":")
    assert dirs.index("/run/host/usr/share") < dirs.index("/usr/share")


def permissions(frontend):
    """The finish-args, with the app id of this port taken out."""
    manifest = flatpak_manifest(frontend)[1]
    return [a.replace(manifest["app-id"], "APP_ID") for a in manifest["finish-args"]]


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_its_flatpak_reaches_the_socket_of_fishermand(frontend):
    # --filesystem=host leaves out /run.
    assert "--filesystem=/run/fisherman" in permissions(frontend)


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_its_flatpak_has_the_permissions_of_the_others(frontend):
    assert permissions(frontend) == permissions("gnome-rune")


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_it_offers_the_phone_form_only_where_the_shipped_one_does(frontend):
    name = frontend.removesuffix("-rune")
    features = ROOT / f"frontends/{name}/features.json"
    if name == "gnome":
        features = ROOT / "shared/walkthrough/features-gnome.json"
    shipped = json.loads(features.read_text(encoding="utf-8"))["features"]
    [phone] = re.findall(r"phone: (true|false),", code(frontend))
    assert (phone == "true") == shipped["phone_companion"].startswith("yes")


def e2e_jobs():
    """The text of the VM install test, split into its trigger and its jobs."""
    text = (ROOT / ".github/workflows/e2e-gnome-rune.yml").read_text(encoding="utf-8")
    trigger, jobs = text.split("\njobs:\n")
    drive, install = jobs.split("\n  install:\n")
    return trigger, drive, install


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_the_vm_install_test_has_it(frontend):
    trigger, drive, install = e2e_jobs()
    assert f"            {frontend}/**\n" in drive
    for job in (drive, install):
        matrix = re.search(r"desktop: \[(.*)\]", job)
        assert matrix, "the job is not a matrix over the desktops"
        assert frontend.removesuffix("-rune") in matrix.group(1).split(", ")
        assert "fail-fast: false" in job


def flatpak_workflow():
    return (ROOT / ".github/workflows/flatpak-gnome-rune.yml").read_text(encoding="utf-8")


def test_the_flatpak_pictures_do_not_ask_the_bundle_for_snap():
    # A release build has no --snap: Rune ignores it and opens a window, so the
    # window is what gets pictured, on a virtual X server.
    script = (ROOT / "shared/wizard/scripts/flatpak-pictures.sh").read_text(encoding="utf-8")
    code = re.sub(r"(?m)^\s*#.*", "", script)
    assert "--snap" not in code and "capture.sh" not in code
    assert "window-pictures.py" in code
    assert "xvfb-run" in flatpak_workflow()


def test_the_flatpak_pictures_have_the_whole_cosmic_theme():
    # COSMIC installs both trees into one theme; some icons are only in extra/.
    for tree in ("freedesktop/scalable", "extra/scalable"):
        assert f"cosmic-icons/{tree}" in flatpak_workflow()


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_a_change_to_what_its_flatpak_takes_builds_it(frontend):
    text = json.dumps(flatpak_manifest(frontend)[1])
    used = set(re.findall(r'(?<![\w-]/)(?<![\w-])(?:frontends/[\w-]+/)?(?:data|flatpak)/[\w./-]+', text))
    build = (ROOT / "shared/wizard/build.rs").read_text(encoding="utf-8")
    used |= {f"{folder}/x.po" for folder in re.findall(r'"([\w/-]*po)",', build)}
    # What the wizard embeds from another folder of shared/.
    source = (ROOT / "shared/wizard/src/companion.rs").read_text(encoding="utf-8")
    embedded = re.findall(r'include_str!\("\.\./\.\./([\w./-]+)"\)', source)
    used |= {f"shared/{path}" for path in embedded}
    # A manifest with a `subdir` names its own files from there.
    used = {f"{frontend}/{u}" if (ROOT / frontend / u).exists() else u for u in used}
    used = {u for u in used if (ROOT / u).exists() or u.endswith("/x.po")}
    steps = yaml.safe_load(flatpak_workflow())["jobs"]["changes"]["steps"]
    globs = steps[-1]["env"]["PATHS"].split()

    def covered(path):
        return any(re.fullmatch(glob.replace("**", "\0").replace("*", "[^/]*")
                                .replace("\0", ".*"), path) for glob in globs)

    assert len(used) >= 5
    assert not {u for u in used if not covered(u)}


def test_the_flatpak_build_images_are_pinned():
    images = re.findall(r"image: (\S*flatpak-github-actions\S*|[a-z]+-[\d.]+@\S*)",
                        flatpak_workflow())
    assert len(images) == len(FRONTENDS)
    for image in images:
        assert re.fullmatch(r"ghcr\.io/flathub-infra/flatpak-github-actions:"
                            r"[\w.-]+@sha256:[0-9a-f]{64}", image), image


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_it_is_walked_with_the_keyboard(frontend):
    tests = (ROOT / frontend / "src/tests.rs").read_text(encoding="utf-8")
    assert "shared/wizard/testing/keyboard_walk.rs" in tests
    assert "keyboard_walk::run(" in tests


def test_the_keyboard_walks_cannot_be_left_out():
    text = (ROOT / ".github/workflows/cargo-test-gnome-rune.yml").read_text(encoding="utf-8")
    job = text.split("\n  test:\n")[1].split("\n  cargo-sources:\n")[0]
    assert "submodules: recursive" in job
    assert "go build" in job and "./cmd/fishermand" in job
    assert "FISHERMAND_BIN:" in job and 'FISHERMAND_REQUIRED: "1"' in job
