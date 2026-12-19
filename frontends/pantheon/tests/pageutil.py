"""Patch a name where the pages use it.

The pages live in four modules (pages_base, pages_start, pages_setup,
pages_run) and `pages` only re-exports them, so a monkeypatch on `pages`
would not reach the code that runs. These helpers patch the name in every
module that has it.
"""

from tuna_installer_pantheon import pages_base, pages_run, pages_setup, pages_start

MODULES = (pages_base, pages_start, pages_setup, pages_run)


def patch(monkeypatch, name, value):
    """Set `name` to `value` in each page module that has it; fails when none does."""
    hit = [m for m in MODULES if hasattr(m, name)]
    assert hit, f"no page module has {name!r}"
    for module in hit:
        monkeypatch.setattr(module, name, value)


def patch_attr(monkeypatch, name, attr, value):
    """Patch `attr` of the module-level object `name` (a module such as
    threading) in each page module that imports it."""
    hit = [m for m in MODULES if hasattr(m, name)]
    assert hit, f"no page module has {name!r}"
    for module in hit:
        monkeypatch.setattr(getattr(module, name), attr, value)
