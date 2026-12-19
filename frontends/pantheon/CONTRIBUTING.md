# Contributing to the Pantheon frontend

## Prerequisites

- Python 3.10+
- PyGObject, GTK 4 and Granite 7 typelibs (`gir1.2-granite-7.0` on Ubuntu,
  `granite-7` on Fedora), `xvfb`, `gettext`
- `pytest`, `ruff`

## Tests

```bash
python3 ../../shared/ci/frontend_tests.py pantheon     # from the repository root
xvfb-run -a python3 -m pytest tests/ -q -p no:cacheprovider --ignore=tests/gui
ruff check --config ruff.toml .
```

## Manual run

```bash
./tuna-installer-pantheon
xvfb-run -a python3 tests/gui/capture-screens.py /tmp/screenshots
```

Read [`AGENTS.md`](AGENTS.md) before you change a page: it lists the rules
(no product string, no copy of `bootc_shared`, the recipe never touches a
file, every literal goes through `_()`).

## Pull requests

- Run the tests and ruff first.
- Check the keyboard path: Tab order, Enter on the default button, Escape on
  a dialog.
- Use an `Assisted-by:` trailer for AI assistance (never `Co-authored-by:`),
  and sign off with `git commit -s`.
