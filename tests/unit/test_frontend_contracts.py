"""Each frontend declares the shared contracts and backend operations it uses (#684).

The declaration is in the metadata file of the frontend
(shared/ci/frontend-gnome.json, frontends/<name>/frontend.json), and
shared/ci/frontend_contracts.py has the rules. These tests hold the real
files to the rules, and make sure that each way to get one wrong fails.
A pass here says that the files agree. It is not evidence of an install.
"""

import copy
import pathlib
import re
import sys

import pytest

REPO = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "shared" / "ci"))

import frontend_contracts as fc  # noqa: E402
import frontend_tests as ft  # noqa: E402

VERSION = (REPO / "shared" / "VERSION").read_text(encoding="utf-8").strip()


@pytest.fixture
def metas():
    return copy.deepcopy(ft.load_all())


def test_every_declaration_is_complete_and_current(metas):
    found = fc.problems(metas, VERSION)
    assert not found, "\n".join(found)


def test_a_frontend_without_a_declaration_fails(metas):
    for key in ("contracts", "backends"):
        changed = copy.deepcopy(metas)
        del changed["gnome"][key]
        assert any(f"gnome: no `{key}`" in p for p in fc.problems(changed, VERSION))


def test_a_new_frontend_must_declare(metas):
    metas["new"] = {"frontend": "new"}
    assert any(p.startswith("new: no `contracts`") for p in fc.problems(metas, VERSION))


def test_a_declaration_without_a_version_fails(metas):
    del metas["gnome"]["contracts"]["version"]
    assert any("contracts.version is None" in p for p in fc.problems(metas, VERSION))


def test_a_version_change_fails_until_the_frontend_is_updated(metas):
    found = fc.problems(metas, "999.0.0")
    for name in set(metas) - fc.PENDING:
        assert any(p.startswith(f"{name}: ") and "999.0.0" in p for p in found), found
        metas[name]["contracts"]["version"] = "999.0.0"
    assert not fc.problems(metas, "999.0.0")


def test_a_pending_frontend_that_declares_leaves_the_pending_list(metas):
    metas["kde"]["contracts"] = metas["gnome"]["contracts"]
    metas["kde"]["backends"] = metas["gnome"]["backends"]
    assert any("remove it from PENDING" in p for p in fc.problems(metas, VERSION))


@pytest.mark.parametrize("change,expected", [
    (lambda m: m["contracts"].update(consumes={}), "consumes"),
    (lambda m: m["contracts"]["consumes"].update(nope="tests/unit/test_main_args.py"),
     "shared/nope/ does not exist"),
    (lambda m: m["contracts"]["consumes"].update(tpm="tests/unit/no_such_test.py"),
     "does not exist"),
    (lambda m: m["contracts"]["consumes"].update(tpm="tests/unit/test_qr_companion.py"),
     "does not read shared/tpm/"),
    (lambda m: m.update(backends={}), "backends"),
    (lambda m: m["backends"].update(other=["probe"]), "unknown backend 'other'"),
    (lambda m: m["backends"].update(legacy=[]), "backends.legacy"),
    (lambda m: m["backends"]["legacy"].append("format"), "unknown operation 'format'"),
])
def test_a_wrong_declaration_fails(metas, change, expected):
    change(metas["gnome"])
    found = fc.problems(metas, VERSION)
    assert any(expected in p for p in found), found


@pytest.mark.parametrize("name,package", [
    ("gnome", "bootc_installer"),
    ("xfce", "frontends/xfce/tuna_installer_xfce"),
    ("pantheon", "frontends/pantheon/tuna_installer_pantheon"),
])
def test_a_python_frontend_lists_each_contract_that_its_code_imports(metas, name, package):
    """Derived from the sources: a new import of a bootc_shared module that
    has a contract directory needs a row in `consumes`."""
    imported = set()
    for path in (REPO / package).rglob("*.py"):
        text = path.read_text(encoding="utf-8")
        for names in re.findall(r"^\s*from bootc_shared import ([^\n(]+|\([^)]*\))", text, re.M):
            imported |= {n.split()[0] for n in names.strip("()").split(",") if n.strip()}
        imported |= set(re.findall(r"^\s*(?:from|import) bootc_shared\.(\w+)", text, re.M))
    contracts = {n for n in imported if (REPO / "shared" / n).is_dir()}
    assert "probe" in contracts, "the search found nothing"
    assert contracts <= set(metas[name]["contracts"]["consumes"])


def test_the_docs_state_the_version_and_the_limit():
    text = (REPO / "shared" / "README.md").read_text(encoding="utf-8")
    section = text[text.index("## What each frontend declares"):].split("\n## ")[0]
    assert "not evidence of a native install" in " ".join(section.split())
    assert f"`{VERSION}`" in section, "name the version of shared/VERSION here"
    for corpus in ("portable-add-plan-v1", "qualification-evidence-v1",
                   "fork-config-v1", "install-checkpoints-v1"):
        assert corpus in section
