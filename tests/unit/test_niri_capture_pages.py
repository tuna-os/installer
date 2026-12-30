"""The Niri capture must hold a frame of every page of installer.qml.

The harness needs PyQt6 to run, so this reads its PAGES table as source; the
harness holds the frames it really grabbed to the same rule.
"""

import ast
import importlib.util
import os

NIRI = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", "..", "frontends", "niri"))


def _read(*path):
    with open(os.path.join(NIRI, *path), encoding="utf-8") as fh:
        return fh.read()


def _coverage():
    spec = importlib.util.spec_from_file_location(
        "niri_page_coverage", os.path.join(NIRI, "tests", "gui", "page_coverage.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _captures():
    for node in ast.parse(_read("tests", "gui", "capture-screens.py")).body:
        if isinstance(node, ast.Assign) and getattr(node.targets[0], "id", "") == "PAGES":
            return {name: page for name, page, _caption in ast.literal_eval(node.value)}
    raise AssertionError("capture-screens.py has no PAGES")


def test_every_qml_page_has_a_capture():
    coverage = _coverage()
    names = coverage.qml_page_names(_read("ui", "installer.qml"))
    assert len(names) > 1
    assert coverage.uncaptured(names, _captures().values()) == []


def test_a_new_qml_page_without_a_capture_is_reported():
    coverage = _coverage()
    qml = _read("ui", "installer.qml").replace('qsTr("Handoff")', 'qsTr("Handoff"), qsTr("Brand new")')
    names = coverage.qml_page_names(qml)
    assert coverage.uncaptured(names, _captures().values()) == ["Brand new"]


def test_the_failed_install_has_its_own_frame():
    assert "22-failed" in _captures()
