"""GNOME refuses a backend or an operation that it does not support (#684).

GNOME has the recipe CLI (`legacy`) only. Before, a request for the daemon
(shared/backend/README.md) was ignored, and the install ran through the
recipe CLI with no message.
"""

import pathlib
import sys

import pytest

REPO = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "shared" / "ci"))

import frontend_contracts as fc  # noqa: E402
import frontend_tests as ft  # noqa: E402
from bootc_shared import fisherman_host  # noqa: E402
from bootc_installer.utils import backend_support  # noqa: E402

DECLARED = ft.load("gnome")["backends"]


def test_the_code_supports_what_the_declaration_says():
    assert set(backend_support.SUPPORTED) == set(DECLARED)


@pytest.mark.parametrize("env", [
    {"TUNA_INSTALLER_BACKEND": "daemon"},
    {"BOOTC_INSTALLER_BACKEND": "Daemon"},
    {"TUNA_USE_FISHERMAND": "1"},
])
def test_the_daemon_is_refused_with_a_reason(env):
    reason = backend_support.refusal(env)
    assert "daemon" in reason and "legacy" in reason
    assert "TUNA_INSTALLER_BACKEND" in reason


@pytest.mark.parametrize("env", [
    {},
    {"TUNA_INSTALLER_BACKEND": "legacy"},
    {"TUNA_INSTALLER_BACKEND": "recipe"},
    {"TUNA_INSTALLER_BACKEND": "auto"},
    {"TUNA_INSTALLER_BACKEND": "legacy", "BOOTC_INSTALLER_BACKEND": "daemon"},
    {"TUNA_USE_FISHERMAND": "0"},
])
def test_the_recipe_cli_and_auto_are_not_refused(env):
    assert backend_support.refusal(env) == ""


@pytest.mark.parametrize("operation", fc.OPERATIONS["legacy"])
def test_an_undeclared_operation_is_refused(operation):
    def argv():
        return fisherman_host.command(operation, in_flatpak=False)
    if operation in DECLARED["legacy"]:
        assert argv()
    else:
        with pytest.raises(ValueError, match=f"unknown fisherman purpose '{operation}'"):
            argv()


def test_one_operation_at_least_is_undeclared():
    """Else the test above refuses nothing."""
    assert set(fc.OPERATIONS["legacy"]) - set(DECLARED["legacy"])
