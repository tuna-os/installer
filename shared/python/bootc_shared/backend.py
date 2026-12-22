"""Which backend installs, and on which sockets: fishermand or the recipe CLI.

The rule is shared/backend/README.md, and shared/backend/cases.json has the
cases. Every frontend follows it, so one environment selects one backend on
each desktop. The order of the names here is the precedence.
"""

import logging
import os
import stat

logger = logging.getLogger("Installer::Backend")

DAEMON = "daemon"
LEGACY = "legacy"

BACKEND_ENV = "TUNA_INSTALLER_BACKEND"
BACKEND_ENV_ALIAS = "BOOTC_INSTALLER_BACKEND"
DAEMON_FLAG_ENV = "TUNA_USE_FISHERMAND"
CAPTURE_ENV = "TUNA_CAPTURE_DIR"
SOCKET_ENVS = ("TUNA_FISHERMAN_SOCKET", "TUNA_FISHERMAND_SOCKET")
SOCKET_DIR_ENVS = ("FISHERMAND_SOCKET_DIR", "FISHERMAN_SOCKET_DIR")

# "recipe" is the old word for legacy. None is auto.
_VALUES = {"daemon": DAEMON, "legacy": LEGACY, "recipe": LEGACY, "auto": None, "": None}

FISHERMAN = "io.tunaos.Fisherman"
DEFAULT_SOCKETS = {
    FISHERMAN: "/run/fisherman/io.tunaos.Fisherman",
    "io.systemd.SysInstall": "/run/systemd/io.systemd.SysInstall",
    "io.systemd.CryptEnroll": "/run/systemd/io.systemd.CryptEnroll",
    "io.systemd.Shutdown": "/run/systemd/io.systemd.Shutdown",
}

_logged = set()


def log_unknown(source, value):
    """Say one time that `source` holds a value that names no backend."""
    if (source, value) not in _logged:
        _logged.add((source, value))
        logger.warning("%s: unknown backend %r, using auto (want daemon or legacy)",
                       source, value)


def is_socket(path):
    """Whether a UNIX socket is at `path`."""
    try:
        return stat.S_ISSOCK(os.stat(path).st_mode)
    except OSError:
        return False


def named(flag=None, environ=None):
    """The backend that the environment or `flag` (--backend=) names:
    DAEMON, LEGACY, or None for auto."""
    environ = os.environ if environ is None else environ
    for source, value in ((BACKEND_ENV, environ.get(BACKEND_ENV)),
                          (BACKEND_ENV_ALIAS, environ.get(BACKEND_ENV_ALIAS)),
                          ("--backend", flag)):
        word = (value or "").strip().lower()
        if word not in _VALUES:
            log_unknown(source, value)
        elif _VALUES[word]:
            return _VALUES[word]
    return DAEMON if environ.get(DAEMON_FLAG_ENV) == "1" else None


def auto(environ=None):
    """The daemon when its socket is there, else legacy. A capture renders
    fixtures and does not follow the machine."""
    environ = os.environ if environ is None else environ
    if environ.get(CAPTURE_ENV):
        return LEGACY
    return DAEMON if is_socket(socket_path(FISHERMAN, environ)) else LEGACY


def _first(names, environ):
    return next((environ[name] for name in names if environ.get(name)), None)


def socket_path(interface, environ=None):
    """The socket that serves `interface`: the one named socket (or its
    sibling with the name of the interface), the socket directory, or the
    default."""
    environ = os.environ if environ is None else environ
    single = _first(SOCKET_ENVS, environ)
    if single:
        sibling = os.path.join(os.path.dirname(single), interface)
        if interface != FISHERMAN and os.path.exists(sibling):
            return sibling
        return single
    directory = _first(SOCKET_DIR_ENVS, environ)
    if directory:
        return os.path.join(directory, interface)
    return DEFAULT_SOCKETS[interface]
