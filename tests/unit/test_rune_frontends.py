"""The frontends on Rune only draw: words and logic are in shared/wizard, once."""

import pathlib
import re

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
