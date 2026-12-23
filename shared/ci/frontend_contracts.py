"""The contract and capability declaration of each frontend (#684).

The metadata file of a frontend (see frontend_tests.py) has two keys:

    contracts.version   the shared/VERSION that the frontend was updated for
    contracts.consumes  {directory in shared/: the test, a path from the
                        repository root, that runs it for this frontend}
    backends            {backend of shared/backend/: the operations of that
                        backend that the frontend uses}

An operation that is not in `backends` is not supported: the frontend
refuses it and gives the reason. It does not use a different backend.

problems() returns each way in which the declarations are wrong.
tests/unit/test_frontend_contracts.py runs it.
"""

from __future__ import annotations

import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, "..", ".."))

# What each backend can do. `legacy`: the subcommands of the fisherman CLI
# (`install` is `fisherman -`). `daemon`: the methods of io.tunaos.Fisherman.
OPERATIONS = {
    "legacy": ("probe", "validate", "plan", "install", "verify", "diagnostics"),
    "daemon": ("Requirements", "Probe", "Validate", "ConfigureTarget", "Install",
               "Handoff", "Cancel"),
}

# The frontends that have no declaration yet (#684). Do not add a name.
PENDING = frozenset({"kde", "cosmic", "niri", "xfce", "pantheon"})


def _contract_problems(contracts, version, repo):
    if not isinstance(contracts, dict):
        yield "`contracts` must be an object"
        return
    if contracts.get("version") != version:
        yield (f"contracts.version is {contracts.get('version')}, but shared/VERSION is "
               f"{version}. Read shared/CHANGELOG.md, update the frontend, then the version")
    consumes = contracts.get("consumes")
    if not isinstance(consumes, dict) or not consumes:
        yield "contracts.consumes must name at least one contract"
        return
    for name, test in consumes.items():
        if not os.path.isdir(os.path.join(repo, "shared", name)):
            yield f"contracts.consumes: shared/{name}/ does not exist"
            continue
        try:
            with open(os.path.join(repo, test), encoding="utf-8") as stream:
                text = stream.read()
        except (OSError, TypeError):
            yield f"contracts.consumes.{name}: the test {test!r} does not exist"
            continue
        # `shared/<name>`, "shared", "<name>" in a path join, or bootc_shared.
        if not re.search(rf"shared[^\w\n]+{name}\b|bootc_shared(\.| import .*\b){name}\b", text):
            yield f"contracts.consumes.{name}: {test} does not read shared/{name}/"


def _backend_problems(backends):
    if not isinstance(backends, dict) or not backends:
        yield "`backends` must name at least one backend"
        return
    for backend, operations in backends.items():
        if backend not in OPERATIONS:
            yield f"unknown backend {backend!r}; known: {', '.join(OPERATIONS)}"
        elif not isinstance(operations, list) or not operations:
            yield f"backends.{backend} must be a list of operations"
        else:
            for operation in operations:
                if operation not in OPERATIONS[backend]:
                    yield f"backends.{backend}: unknown operation {operation!r}"


def problems(metas, version, repo=REPO):
    """What is wrong with the declarations in `metas`, {frontend: metadata},
    for the contracts version `version`. An empty list: nothing."""
    found = []
    for name, meta in metas.items():
        missing = [key for key in ("contracts", "backends") if key not in meta]
        if name in PENDING:
            if len(missing) == 2:
                continue
            found.append(f"{name}: has a declaration; remove it from PENDING")
        found += [f"{name}: no `{key}` in its metadata file" for key in missing]
        if "contracts" in meta:
            found += [f"{name}: {p}"
                      for p in _contract_problems(meta["contracts"], version, repo)]
        if "backends" in meta:
            found += [f"{name}: {p}" for p in _backend_problems(meta["backends"])]
    return found
