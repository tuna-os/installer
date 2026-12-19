"""The wizard pages. The code is in three modules; this one re-exports it.

    pages_base   the helpers, Page, SearchListPage and the region state
    pages_start  welcome to disk: language, keyboard, time zone, network,
                 pre-release, agreement, RST, welcome, source, destination, wipe
    pages_setup  setup, identity and confirm
    pages_run    progress, recovery key, handoff and done

Each module lists its names in `__all__`, private ones that a test or another
page uses included.
"""

from .pages_base import *  # noqa: F401,F403
from .pages_run import *  # noqa: F401,F403
from .pages_setup import *  # noqa: F401,F403
from .pages_start import *  # noqa: F401,F403
