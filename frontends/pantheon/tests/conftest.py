import os
import sys

# Make the repo root importable so `from tuna_installer_pantheon import ...`
# works regardless of how pytest is invoked.
_Pantheon = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, _Pantheon)
# bootc_shared, the contract code shared with GNOME, for a test that imports
# it before it imports tuna_installer_pantheon (whose __init__ does the same).
sys.path.insert(0, os.path.normpath(os.path.join(_Pantheon, "..", "..", "shared", "python")))


import pytest  # noqa: E402


@pytest.fixture(autouse=True)
def _no_real_plan(monkeypatch):
    """No test asks a real fisherman for an install plan: the confirm page
    gets "no plan" (an older fisherman) unless a test gives it one."""
    from tuna_installer_pantheon import core
    monkeypatch.setattr(core, "request_plan", lambda recipe: (None, "no plan in tests"))


@pytest.fixture(autouse=True)
def _no_real_daemon(monkeypatch):
    """No test follows a fishermand socket of the machine: auto is the
    legacy backend unless a test gives it a socket."""
    from bootc_shared import backend
    monkeypatch.setattr(backend, "is_socket", lambda path: False)
