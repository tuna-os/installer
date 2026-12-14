#!/usr/bin/env python3
"""Backend selection contract reference (shared/backend/).

Pure functions over an env mapping; no I/O. Frontends (KDE, Niri, COSMIC,
XFCE) implement the same rules natively; cases.json pins the behaviour and
tests/unit/test_shared_backend.py checks this reference against it.

Selection tiers (first decisive tier wins):
1. Explicit tier: TUNA_INSTALLER_BACKEND if the variable is present, else
   BOOTC_INSTALLER_BACKEND if present. Presence counts even when empty.
   Normalised (strip, lower): "daemon" -> daemon, "legacy"/"recipe" ->
   legacy. "auto", empty and unknown values abstain *and* block the other
   alias (they are the same tier), then fall through.
2. Capturing: TUNA_CAPTURE_DIR present -> legacy.
3. Fishermand flag: TUNA_USE_FISHERMAND exactly "1" -> daemon.
4. Auto: daemon iff the Fisherman socket path is a UNIX socket.

Socket paths: a single-socket env (TUNA_FISHERMAN_SOCKET, alias
TUNA_FISHERMAND_SOCKET) wins over the directory env (FISHERMAND_SOCKET_DIR,
alias FISHERMAN_SOCKET_DIR), which wins over the default dir (/run/fisherman
for io.tunaos.Fisherman, /run/systemd otherwise). For non-main interfaces a
sibling socket next to the single-socket path wins when it exists.
Empty socket env values count as absent (unlike the backend variables).
"""

DAEMON = "daemon"
LEGACY = "legacy"
AUTO = "auto"

CANONICAL_BACKEND_VAR = "TUNA_INSTALLER_BACKEND"
BOOTC_BACKEND_VAR = "BOOTC_INSTALLER_BACKEND"
FISHERMAND_FLAG_VAR = "TUNA_USE_FISHERMAND"
CAPTURE_DIR_VAR = "TUNA_CAPTURE_DIR"

MAIN_INTERFACE = "io.tunaos.Fisherman"
SINGLE_SOCKET_VARS = ("TUNA_FISHERMAN_SOCKET", "TUNA_FISHERMAND_SOCKET")
SOCKET_DIR_VARS = ("FISHERMAND_SOCKET_DIR", "FISHERMAN_SOCKET_DIR")
DEFAULT_DIRS = {MAIN_INTERFACE: "/run/fisherman"}


def _explicit(env, log=None):
    for var in (CANONICAL_BACKEND_VAR, BOOTC_BACKEND_VAR):
        if var in env:
            value = env[var].strip().lower()
            if value == DAEMON:
                return DAEMON
            if value in (LEGACY, "recipe"):
                return LEGACY
            if value not in ("", AUTO) and log is not None:
                log(var, value)
            return None  # tier consumed, value abstains
    return None


def resolve_backend(env, socket_is_socket=False, log=None):
    """Return "daemon" or "legacy" for env mapping `env`.

    `log`, when given, receives (variable, value) for an unknown explicit
    value, so a caller can report it once.
    """
    picked = _explicit(env, log)
    if picked is not None:
        return picked
    if CAPTURE_DIR_VAR in env:
        return LEGACY
    if env.get(FISHERMAND_FLAG_VAR) == "1":
        return DAEMON
    return DAEMON if socket_is_socket else LEGACY


def _first_nonempty(env, names):
    for name in names:
        value = env.get(name)
        if value:
            return value
    return None


def resolve_socket(env, interface, sibling_exists=False):
    """Socket path for `interface` under env mapping `env`."""
    single = _first_nonempty(env, SINGLE_SOCKET_VARS)
    if interface == MAIN_INTERFACE:
        if single:
            return single
    elif single:
        sibling = single.rsplit("/", 1)[0] + "/" + interface if "/" in single else interface
        if sibling_exists:
            return sibling
        return single
    directory = _first_nonempty(env, SOCKET_DIR_VARS)
    if directory is None:
        directory = DEFAULT_DIRS.get(interface, "/run/systemd")
    return directory.rstrip("/") + "/" + interface