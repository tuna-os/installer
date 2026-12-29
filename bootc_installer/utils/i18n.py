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


_RTL_LANGUAGES = frozenset(
    ("ar", "ckb", "dv", "fa", "he", "ks", "ps", "sd", "ug", "ur", "yi"))


def is_rtl(locale_code: str) -> bool:
    """Whether the language of `locale_code` is written right to left."""
    base, _sep, modifier = (locale_code or "").partition("@")
    base = base.split(".", 1)[0]
    if modifier == "devanagari":
        return False
    # Punjabi is Shahmukhi (right to left) in Pakistan only.
    return base == "pa_PK" or base.split("_", 1)[0] in _RTL_LANGUAGES


_C_LOCALES = ("C", "POSIX", "C.UTF-8", "C.utf8")


def language_candidates(locale_code: str) -> list[str]:
    """Return gettext LANGUAGE lookup candidates for a locale like `de_DE.UTF-8`."""
    base = (locale_code or "").partition("@")[0].split(".", 1)[0].strip()
    if not base or base in ("C", "POSIX"):
        return []
    if base in _SCRIPT_CANDIDATES:
        return list(_SCRIPT_CANDIDATES[base])
    lang = base.split("_", 1)[0]
    return [base, lang] if lang != base else [base]


def _bind_domains(localedir: str | None) -> None:
    """Bind C and Python gettext domains to `localedir`."""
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


def _set_lc_messages(locale_code: str) -> None:
    """Switch C/libc LC_MESSAGES without changing LANG, LC_NUMERIC, or LC_CTYPE.

    When `locale_code` is not generated on the live image, keep an existing
    non-C locale or fall back to en_US.UTF-8 so glibc/Gtk.Builder continues to
    honour LANGUAGE instead of ignoring it under C/POSIX.
    """
    prev = ""
    try:
        prev = locale.setlocale(locale.LC_MESSAGES)
    except locale.Error:
        pass
    candidates = []
    if locale_code:
        candidates.append(locale_code)
    if prev and prev not in _C_LOCALES:
        candidates.append(prev)
    candidates.append("en_US.UTF-8")
    for cand in candidates:
        try:
            locale.setlocale(locale.LC_MESSAGES, cand)
            return
        except locale.Error:
            continue
    logger.warning(
        "Unsupported locale %s and no non-C fallback available; keeping %s",
        locale_code,
        prev or "C",
    )


def bind(localedir):
    """Point every gettext user in the process at DOMAIN in `localedir`."""
    global _localedir
    if localedir is not None:
        _localedir = localedir
    try:
        locale.setlocale(locale.LC_ALL, "")
    except locale.Error as e:
        logger.warning("Unsupported locale, the interface stays in English: %s", e)
    _bind_domains(localedir)


def set_language(locale_code: str, localedir: str | None = None) -> None:
    """Switch message lookup to `locale_code` and rebind gettext."""
    candidates = language_candidates(locale_code)
    if candidates:
        os.environ["LANGUAGE"] = ":".join(candidates)
    else:
        os.environ.pop("LANGUAGE", None)
    if locale_code:
        os.environ["LC_MESSAGES"] = locale_code
    else:
        os.environ.pop("LC_MESSAGES", None)
    target_dir = localedir if localedir is not None else _localedir
    if target_dir is None:
        target_dir = gettext.bindtextdomain(DOMAIN)
    _set_lc_messages(locale_code)
    _bind_domains(target_dir)
