"""The one gettext domain, and the one place that binds it.

Three things must agree or no translation loads (#311): the domain meson
builds the catalogs under (po/meson.build), the domain the C library uses for
the GTK templates, and the domain Python's gettext uses for `_()` in the
modules. tests/unit/test_i18n.py holds them together.
"""

import gettext
import locale
import logging
import os

logger = logging.getLogger("Installer::I18n")

DOMAIN = "bootc-installer"
_localedir: str | None = None

_SCRIPT_CANDIDATES = {
    "zh_CN": ["zh_CN", "zh_Hans", "zh"],
    "zh_SG": ["zh_SG", "zh_Hans", "zh"],
    "zh_TW": ["zh_TW", "zh_Hant", "zh"],
    "zh_HK": ["zh_HK", "zh_Hant", "zh"],
    "zh_MO": ["zh_MO", "zh_Hant", "zh"],
}


def language_candidates(locale_code: str) -> list[str]:
    """Return gettext LANGUAGE lookup candidates for a locale like `de_DE.UTF-8`."""
    base = (locale_code or "").split(".", 1)[0].split("@", 1)[0].strip()
    if not base or base in ("C", "POSIX"):
        return []
    if base in _SCRIPT_CANDIDATES:
        return list(_SCRIPT_CANDIDATES[base])
    lang = base.split("_", 1)[0]
    return [base, lang] if lang != base else [base]


def _bind_domain(localedir: str | None, locale_name: str = "") -> None:
    """Bind C and Python gettext domains for `locale_name` (default env locale)."""
    try:
        locale.setlocale(locale.LC_ALL, locale_name)
    except locale.Error as e:
        logger.warning("Unsupported locale, the interface stays in English: %s", e)
        if locale_name:
            try:
                locale.setlocale(locale.LC_ALL, "")
            except locale.Error:
                pass
    # The C library: Gtk.Builder translates the templates through it. A libc
    # without gettext (musl) has none of these; the Python side still works.
    if hasattr(locale, "bindtextdomain"):
        if localedir:
            locale.bindtextdomain(DOMAIN, localedir)
        locale.textdomain(DOMAIN)
        if hasattr(locale, "bind_textdomain_codeset"):
            locale.bind_textdomain_codeset(DOMAIN, "UTF-8")
    # Python: the modules do `from gettext import gettext as _`, which reads
    # the module-level default domain. gettext.install() alone does not set
    # it; it only puts a `_` into builtins.
    if localedir:
        gettext.bindtextdomain(DOMAIN, localedir)
    gettext.textdomain(DOMAIN)
    gettext.install(DOMAIN, localedir)


def bind(localedir):
    """Point every gettext user in the process at DOMAIN in `localedir`."""
    global _localedir
    if localedir is not None:
        _localedir = localedir
    _bind_domain(localedir)


def set_language(locale_code: str, localedir: str | None = None) -> None:
    """Switch the active process language to `locale_code` and rebind gettext."""
    candidates = language_candidates(locale_code)
    if candidates:
        os.environ["LANGUAGE"] = ":".join(candidates)
    else:
        os.environ.pop("LANGUAGE", None)
    if locale_code:
        os.environ["LC_MESSAGES"] = locale_code
        os.environ["LANG"] = locale_code
    target_dir = localedir if localedir is not None else _localedir
    if target_dir is None:
        target_dir = gettext.bindtextdomain(DOMAIN)
    _bind_domain(target_dir, locale_name=locale_code)
