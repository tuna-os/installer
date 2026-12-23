"""Which backends GNOME supports, and the refusal of the others (#684).

GNOME installs through the recipe CLI only. The variables that select a
backend are in shared/backend/README.md. When they name a backend that
GNOME does not have, the installer stops with the reason: an install through
a different backend is not what the person asked for. Auto (no variable
names a backend) selects from SUPPORTED.
"""

from bootc_shared import backend

# `backends` of shared/ci/frontend-gnome.json is the declaration;
# tests/unit/test_gnome_backend_support.py keeps the two equal.
SUPPORTED = (backend.LEGACY,)


def refusal(environ=None) -> str:
    """Why the backend that the environment names cannot be used, or ""."""
    wanted = backend.named(environ=environ)
    if wanted is None or wanted in SUPPORTED:
        return ""
    return (f"The GNOME installer does not support the backend {wanted!r}. "
            f"It supports: {', '.join(SUPPORTED)}. Unset {backend.BACKEND_ENV}, "
            f"{backend.BACKEND_ENV_ALIAS} and {backend.DAEMON_FLAG_ENV}, "
            f"or set {backend.BACKEND_ENV}={backend.LEGACY}.")
