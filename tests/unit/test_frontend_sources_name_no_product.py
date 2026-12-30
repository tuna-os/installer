"""No frontend source names a product in a string it runs with.

CLAUDE.md: no "TunaOS", "Bluefin" or other product in any frontend; the
product comes from the branding resolver (shared/branding/README.md).
KDE's main.cpp set the application name to "TunaOS Installer" and no test
saw it. This one reads the runtime sources of all six frontends and fails
on a string literal that holds a product name. Comments, docstrings and
test code are not runtime strings and are skipped.

It also reads the declarative files that name the app to a user: .blp,
.ui and .qml markup, .desktop entries and metainfo/appdata XML. There every
text is user-facing, so a product name or a link to a retired per-frontend
repo (tuna-os/tuna-installer-*) fails, comments included for XML. The one
place a name may stay is ALLOWED below, each with its reason. A
StartupWMClass must equal the id the frontend sets (APP_IDS).
"""

import pathlib
import re
import unittest

REPO = pathlib.Path(__file__).resolve().parents[2]

PRODUCTS = ("TunaOS", "Bluefin")

# Runtime source trees and the file types read in each.
SOURCES = {
    "bootc_installer": (".py",),
    "frontends/kde/src": (".cpp", ".h", ".qml"),
    "frontends/kde/modules": (".qml", ".js"),
    "frontends/cosmic/src": (".rs",),
    "shared/rust/src": (".rs",),
    "frontends/niri/installer": (".go",),
    "frontends/niri/ui": (".qml", ".js"),
    "frontends/xfce/tuna_installer_xfce": (".py",),
    "frontends/pantheon/tuna_installer_pantheon": (".py",),
}

# The retired per-frontend repos: the monorepo is tuna-os/installer.
STALE_URL = re.compile(r"tuna-os/tuna-installer-|tuna-os/bootc-installer")

# Declarative files: (tree, glob). Every line is user-facing text.
DECLARATIVE = (
    ("bootc_installer", "*.blp"), ("bootc_installer", "*.ui"),
    ("data", "*.desktop*"), ("data", "*.appdata.xml*"),
    ("frontends", "*/data/*.desktop"), ("frontends", "*/data/*.metainfo.xml"),
    ("frontends", "*/ui/*.qml"), ("frontends", "kde/modules/**/*.qml"),
    ("frontends", "kde/src/**/*.qml"),
)

# (path relative to the repo, why a product name may stay there).
ALLOWED = {}

# The id each frontend really sets (readiness stamp / application id).
APP_IDS = {
    "cosmic": "org.tunaos.InstallerCosmic",   # main.rs APP_ID
    "kde": "org.tunaos.InstallerKde",         # main.cpp setDesktopFileName
    "xfce": "org.tunaos.InstallerXfce",       # app.py APP_ID
    "pantheon": "org.tunaos.InstallerPantheon",  # app.py APP_ID
    "niri": "org.tunaos.InstallerNiri",  # //@ pragma AppId on fix/niri-hig-r2
}

# A string literal in C-like and Python sources: "..." or '...'.
_LITERAL = re.compile(r'"(?:[^"\\\n]|\\.)*"|\'(?:[^\'\\\n]|\\.)*\'')
_COMMENT = {".cpp": "//", ".h": "//", ".qml": "//", ".js": "//", ".rs": "//",
            ".go": "//", ".py": "#"}


def _runtime_lines(path):
    """(number, line) for each line of `path` that runs: no Rust test
    module, no Python docstring, no comment-only line."""
    text = path.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()
    if path.suffix == ".rs" and "#[cfg(test)]" in text:
        lines = lines[: next(i for i, text_line in enumerate(lines) if "#[cfg(test)]" in text_line)]
    in_doc = False
    for n, line in enumerate(lines, 1):
        stripped = line.strip()
        if path.suffix == ".py":
            quotes = stripped.count('"""') + stripped.count("'''")
            if in_doc or stripped.startswith(('"""', "'''")):
                if in_doc and quotes % 2 == 1:
                    in_doc = False
                elif not in_doc and quotes % 2 == 1:
                    in_doc = True
                continue
        if stripped.startswith(_COMMENT[path.suffix]):
            continue
        # Drop a trailing comment, unless the marker is inside a string.
        marker = _COMMENT[path.suffix]
        code = line
        idx = code.find(marker)
        if idx >= 0 and not any(m.start() < idx < m.end() for m in _LITERAL.finditer(code)):
            code = code[:idx]
        yield n, code


def _is_test(path):
    name = path.name
    return (name.endswith("_test.go") or name.startswith("test_")
            or "tests" in path.parts or "test" in path.parts)


def offenders():
    found = []
    for tree, suffixes in SOURCES.items():
        root = REPO / tree
        for path in sorted(root.rglob("*")):
            if path.suffix not in suffixes or not path.is_file() or _is_test(path):
                continue
            for n, code in _runtime_lines(path):
                for literal in _LITERAL.findall(code):
                    if any(p in literal for p in PRODUCTS):
                        found.append(f"{path.relative_to(REPO)}:{n}: {literal}")
    return found


_COMMENT_LINE = re.compile(r"^\s*(//|#)")


def declarative_offenders():
    found = []
    for tree, pattern in DECLARATIVE:
        for path in sorted((REPO / tree).glob(pattern)):
            rel = path.relative_to(REPO).as_posix()
            if not path.is_file() or _is_test(path) or rel in ALLOWED:
                continue
            xml = path.suffix == ".xml" or path.name.endswith(".xml.in")
            for n, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                # Code comments in markup are not shown; XML and .desktop are.
                if not xml and not path.name.count(".desktop") and _COMMENT_LINE.match(line):
                    continue
                low = line.lower()
                # The app id org.tunaos.* and the Exec/Icon names are identifiers.
                text = re.sub(r"org\.tunaos(?:\.\w+)?|tuna-installer-[a-z]+", "", line)
                if (any(p.lower() in text.lower() for p in PRODUCTS)
                        or STALE_URL.search(line) or "keyword>tunaos<" in low):
                    found.append(f"{rel}:{n}: {line.strip()}")
    return found


class FrontendSourcesNameNoProduct(unittest.TestCase):
    def test_no_runtime_string_names_a_product(self):
        self.assertEqual(offenders(), [], "a frontend source names a product; "
                         "read it from the branding resolver instead")

    def test_no_declarative_file_names_a_product_or_stale_repo(self):
        self.assertEqual(declarative_offenders(), [], "a .desktop, metainfo, "
                         ".blp, .ui or .qml file names a product or a retired repo")

    def test_startup_wm_class_matches_the_app_id(self):
        # GTK 3 on X11 derives WM_CLASS from the program name, not from the
        # application id: the XFCE window reports "Tuna-installer-xfce"
        # (measured under Xvfb).
        wm_class = {"xfce": "Tuna-installer-xfce"}
        for name, app_id in APP_IDS.items():
            desktop = REPO / "frontends" / name / "data" / f"{app_id}.desktop"
            lines = desktop.read_text().splitlines()
            want = wm_class.get(name, app_id)
            self.assertIn(f"StartupWMClass={want}", lines, desktop.name)

    def test_the_declarative_check_sees_a_stale_repo(self):
        self.assertTrue(STALE_URL.search("https://github.com/tuna-os/tuna-installer-kde/issues"))

    def test_the_check_sees_a_product_string(self):
        # The scan must catch the case that slipped through (KDE main.cpp).
        sample = 'app.setApplicationName(u"TunaOS Installer"_s);'
        self.assertTrue(any("TunaOS" in lit for lit in _LITERAL.findall(sample)))


if __name__ == "__main__":
    unittest.main()
