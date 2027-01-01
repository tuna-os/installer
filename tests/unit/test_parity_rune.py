"""No desktop loses a feature when its Rune frontend takes over (gate 3 of
docs/decisions/rune-frontends.md): shared/walkthrough/features-rune.json has
every row, and each cell has tests that hold it."""

import importlib.util
import pathlib
import re

import pytest

ROOT = pathlib.Path(__file__).resolve().parents[2]
_spec = importlib.util.spec_from_file_location(
    "parity_features_rune", ROOT / "shared/walkthrough/features.py")
features = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(features)

ROWS = features.load_rows()
RUNE = features.load_rune(ROWS)


def test_the_committed_tables_are_the_generated_ones():
    document = pathlib.Path(features.PARITY).read_text(encoding="utf-8")
    committed = features.committed_table(document, features.RUNE_BEGIN, features.RUNE_END)
    assert committed == features.generated_rune_table(), \
        "run: python3 shared/walkthrough/features.py"


@pytest.mark.parametrize("row", [row["id"] for row in ROWS])
def test_rune_has_the_feature_and_a_test_for_it(row):
    entry = RUNE["features"][row]
    assert features.claims_yes(entry["cell"]), \
        "a feature that Rune leaves out goes in `lost`, with the decision"
    assert entry["tests"]
    for test in entry["tests"]:
        path, _, name = test.partition("::")
        source = (ROOT / path).read_text(encoding="utf-8")
        if name.startswith("test_") or not name:
            assert f"def {name}" in source, test
        else:
            assert re.search(rf"#\[test\]\s+fn {name}\(", source), f"{test} is not a test"


def test_what_is_left_out_says_who_had_it_and_who_decided():
    known = {frontend for frontend, _title, _path in features.FRONTENDS}
    for loss in RUNE["lost"]:
        assert loss["had"] and set(loss["had"]) <= known, loss
        if loss["decision"]:
            assert (ROOT / loss["decision"]).is_file(), loss


def test_a_manifest_with_another_row_is_refused(tmp_path):
    path = tmp_path / "features-rune.json"
    path.write_text('{"features": {"nothing": {"cell": "yes", "tests": []}}, "lost": []}')
    with pytest.raises(features.FeatureError, match="nothing"):
        features.load_rune(ROWS, path)
