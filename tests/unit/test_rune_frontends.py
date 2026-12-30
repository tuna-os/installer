"""The frontends on Rune only draw: words and logic are in shared/wizard, once."""

import json
import pathlib
import re
import tomllib

import pytest

ROOT = pathlib.Path(__file__).resolve().parents[2]
FRONTENDS = [
    "cosmic-rune",
    "gnome-rune",
    "kde-rune",
    "niri-rune",
    "pantheon-rune",
    "xfce-rune",
]
TOOLKIT = "https://github.com/hanthor/rune-adwaita"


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


def toolkit_dependencies(table):
    """Every dependency on the toolkit, in whichever table of a manifest."""
    for value in table.values():
        if isinstance(value, dict):
            if value.get("git") == TOOLKIT:
                yield value
            else:
                yield from toolkit_dependencies(value)


def toolkit_pins():
    """The rev each manifest asks for. They must all be full commit ids."""
    pins = {}
    for frontend in FRONTENDS:
        name = f"{frontend}/Cargo.toml"
        manifest = tomllib.loads((ROOT / name).read_text(encoding="utf-8"))
        revs = [d.get("rev", "") for d in toolkit_dependencies(manifest)]
        assert revs, f"{name} has no git dependency on {TOOLKIT}"
        for rev in revs:
            assert re.fullmatch(r"[0-9a-f]{40}", rev), f"{name}: not a full rev: {rev!r}"
        pins[name] = set(revs)
    return pins


def toolkit_pin():
    pins = toolkit_pins()
    revs = set().union(*pins.values())
    assert len(revs) == 1, f"the manifests pin different toolkit commits: {pins}"
    return revs.pop()


def test_all_pin_one_toolkit_commit():
    toolkit_pin()


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_its_lock_has_the_toolkit_pin(frontend):
    pin = toolkit_pin()
    name = f"{frontend}/Cargo.lock"
    lock = tomllib.loads((ROOT / name).read_text(encoding="utf-8"))
    sources = {p["source"] for p in lock["package"]
               if p.get("source", "").startswith(f"git+{TOOLKIT}?")}
    assert sources, f"{name} has no source from {TOOLKIT}"
    assert sources == {f"git+{TOOLKIT}?rev={pin}#{pin}"}, f"{name} disagrees with {pin}"


def test_the_flatpak_sources_have_the_toolkit_pin():
    pin = toolkit_pin()
    name = "gnome-rune/flatpak/cargo-sources.json"
    sources = json.loads((ROOT / name).read_text(encoding="utf-8"))
    commits = {s["commit"] for s in sources
               if s["type"] == "git" and s["url"] == TOOLKIT}
    assert commits == {pin}, f"{name} disagrees with {pin}: {commits}"


def e2e_jobs():
    """The text of the VM install test, split into its trigger and its jobs."""
    text = (ROOT / ".github/workflows/e2e-gnome-rune.yml").read_text(encoding="utf-8")
    trigger, jobs = text.split("\njobs:\n")
    drive, install = jobs.split("\n  install:\n")
    return trigger, drive, install


@pytest.mark.parametrize("frontend", FRONTENDS)
def test_the_vm_install_test_has_it(frontend):
    trigger, drive, install = e2e_jobs()
    assert f'- "{frontend}/**"' in trigger
    for job in (drive, install):
        matrix = re.search(r"desktop: \[(.*)\]", job)
        assert matrix, "the job is not a matrix over the desktops"
        assert frontend.removesuffix("-rune") in matrix.group(1).split(", ")
        assert "fail-fast: false" in job
