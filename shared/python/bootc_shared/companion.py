"""The form that the phone companion serves: shared/companion/form.html.

The Rune wizard embeds the same file (shared/wizard/src/companion.rs). Its
``__T_*__`` and other ``__NAME__`` marks are for the server to fill in.
"""

from bootc_shared import _data

with open(_data.path("companion/form.html"), encoding="utf-8") as _stream:
    FORM_HTML = _stream.read()
