"""One gettext domain, and a template that describes this tree (#311).

51 `.po` files shipped and none was ever loaded: meson built the catalogs as
`vanilla-installer`, the launcher bound `bootc_installer`, POTFILES listed
files of another project, and Python's own gettext was never pointed at a
domain at all.
"""

import ast
import gettext
import importlib.util
import locale
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
from unittest.mock import patch

import pytest

from bootc_installer.utils import i18n

ROOT = pathlib.Path(__file__).resolve().parents[2]
PO = ROOT / "po"

_spec = importlib.util.spec_from_file_location("update_pot", PO / "update-pot.py")
update_pot = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(update_pot)


def _meson_domain():
    match = re.search(r"i18n\.gettext\(\s*'([^']+)'", (PO / "meson.build").read_text())
    assert match, "po/meson.build has no i18n.gettext() call"
    return match.group(1)


# ── one domain ───────────────────────────────────────────────────────────────

def test_meson_builds_the_domain_the_launcher_binds():
    assert _meson_domain() == i18n.DOMAIN


def test_the_launcher_binds_through_the_one_module():
    text = (ROOT / "bootc_installer" / "bootc-installer.in").read_text()
    assert "from bootc_installer.utils import i18n" in text
    assert "i18n.bind(localedir)" in text
    # No second place that could name another domain.
    assert not re.search(r"\b(bindtextdomain|textdomain|gettext\.install)\s*\(", text)


def test_no_other_module_names_a_domain():
    offenders = []
    for path in (ROOT / "bootc_installer").rglob("*.py"):
        if path.name == "i18n.py":
            continue
        if re.search(r"\b(bindtextdomain|textdomain)\s*\(", path.read_text(encoding="utf-8")):
            offenders.append(str(path.relative_to(ROOT)))
    assert offenders == []


def test_the_settings_schema_uses_the_same_domain():
    schema = (ROOT / "data" / "org.bootcinstaller.Installer.gschema.xml").read_text()
    assert re.search(r'gettext-domain="([^"]+)"', schema).group(1) == i18n.DOMAIN


def test_the_template_is_named_after_the_domain():
    assert [p.name for p in PO.glob("*.pot")] == [f"{i18n.DOMAIN}.pot"]


# ── the binding really translates ────────────────────────────────────────────

def _write_mo(path, catalog):
    """A minimal GNU .mo file: no msgfmt needed."""
    catalog = {"": "Content-Type: text/plain; charset=UTF-8\n", **catalog}
    keys = sorted(catalog)
    ids = [k.encode() for k in keys]
    strs = [catalog[k].encode() for k in keys]
    n = len(keys)
    id_table, str_table = 28, 28 + 8 * n
    offset = str_table + 8 * n
    index, blob = [], b""
    for chunk in ids + strs:
        index.append((len(chunk), offset + len(blob)))
        blob += chunk + b"\0"
    data = struct.pack("<Iiiiiii", 0x950412DE, 0, n, id_table, str_table, 0, 0)
    for length, where in index:
        data += struct.pack("<ii", length, where)
    path.parent.mkdir(parents=True)
    path.write_bytes(data + blob)


def _snapshot_i18n_state():
    return {
        "env": {k: os.environ.get(k) for k in ("LANG", "LANGUAGE", "LC_MESSAGES")},
        "localedir": i18n._localedir,
        "gettext_domain": gettext.textdomain(),
        "gettext_dir": gettext.bindtextdomain(i18n.DOMAIN),
        "locale_domain": locale.textdomain(None) if hasattr(locale, "textdomain") else None,
        "locale_dir": (
            locale.bindtextdomain(i18n.DOMAIN, None)
            if hasattr(locale, "bindtextdomain")
            else None
        ),
        "lc_all": locale.setlocale(locale.LC_ALL),
    }


def _restore_i18n_state(snap):
    for key, val in snap["env"].items():
        if val is None:
            os.environ.pop(key, None)
        else:
            os.environ[key] = val
    i18n._localedir = snap["localedir"]
    gettext.bindtextdomain(i18n.DOMAIN, snap["gettext_dir"])
    gettext.textdomain(snap["gettext_domain"])
    if hasattr(locale, "bindtextdomain") and snap["locale_dir"]:
        locale.bindtextdomain(i18n.DOMAIN, snap["locale_dir"])
    if hasattr(locale, "textdomain") and snap["locale_domain"]:
        locale.textdomain(snap["locale_domain"])
    try:
        locale.setlocale(locale.LC_ALL, snap["lc_all"])
    except locale.Error:
        pass


def test_bind_makes_the_modules_underscore_translate(tmp_path):
    """The modules do `from gettext import gettext as _`. That reads Python's
    default domain, which gettext.install() does not set: with only the old
    three lines in the launcher, this stayed English even with the right
    name."""
    _write_mo(tmp_path / "de" / "LC_MESSAGES" / f"{i18n.DOMAIN}.mo", {"Weak": "Schwach"})
    snap = _snapshot_i18n_state()
    try:
        os.environ["LANGUAGE"] = "de"
        i18n.bind(str(tmp_path))
        from gettext import gettext as _
        assert gettext.textdomain() == i18n.DOMAIN
        assert _("Weak") == "Schwach"
        assert _("Not in the catalog") == "Not in the catalog"
    finally:
        _restore_i18n_state(snap)


def test_set_language_switches_gettext_immediately_and_back(tmp_path):
    _write_mo(tmp_path / "de" / "LC_MESSAGES" / f"{i18n.DOMAIN}.mo", {"Next": "Weiter"})
    snap = _snapshot_i18n_state()
    try:
        os.environ.pop("LANGUAGE", None)
        os.environ["LANG"] = "en_US.UTF-8"
        i18n.bind(str(tmp_path))
        i18n.set_language("de_DE.UTF-8")
        assert gettext.gettext("Next") == "Weiter"
        assert os.environ.get("LANG") == "en_US.UTF-8"
        i18n.set_language("en_US.UTF-8")
        assert gettext.gettext("Next") == "Next"
        assert os.environ.get("LANG") == "en_US.UTF-8"
    finally:
        _restore_i18n_state(snap)


def test_set_language_only_touches_lc_messages_and_keeps_non_c_fallback(tmp_path):
    _write_mo(tmp_path / "fr" / "LC_MESSAGES" / f"{i18n.DOMAIN}.mo", {"Next": "Suivant"})
    snap = _snapshot_i18n_state()
    calls = []

    def fake_setlocale(category, loc=None):
        calls.append((category, loc))
        if loc is None:
            return "en_US.UTF-8"
        if loc == "fr_FR.UTF-8":
            raise locale.Error("unsupported locale setting")
        return loc

    try:
        os.environ.pop("LANG", None)
        with patch.object(i18n.locale, "setlocale", side_effect=fake_setlocale):
            i18n.set_language("fr_FR.UTF-8", localedir=str(tmp_path))
        assert "LANG" not in os.environ
        assert os.environ["LANGUAGE"] == "fr_FR:fr"
        assert all(cat == locale.LC_MESSAGES for cat, _loc in calls)
        assert (locale.LC_MESSAGES, "en_US.UTF-8") in calls
        assert gettext.gettext("Next") == "Suivant"
    finally:
        _restore_i18n_state(snap)


def test_set_language_does_not_leak_env_or_localedir(tmp_path, monkeypatch):
    _write_mo(tmp_path / "de" / "LC_MESSAGES" / f"{i18n.DOMAIN}.mo", {"Next": "Weiter"})
    monkeypatch.setenv("LANG", "C.UTF-8")
    monkeypatch.setenv("LANGUAGE", "en")
    monkeypatch.setenv("LC_MESSAGES", "C.UTF-8")
    monkeypatch.setattr(i18n, "_localedir", "/orig/locale")

    snap = _snapshot_i18n_state()
    try:
        i18n.bind(str(tmp_path))
        i18n.set_language("de_DE.UTF-8")
        assert os.environ["LANGUAGE"] == "de_DE:de"
        assert os.environ["LC_MESSAGES"] == "de_DE.UTF-8"
        assert os.environ["LANG"] == "C.UTF-8"
        assert i18n._localedir == str(tmp_path)
    finally:
        _restore_i18n_state(snap)

    assert os.environ.get("LANG") == "C.UTF-8"
    assert os.environ.get("LANGUAGE") == "en"
    assert os.environ.get("LC_MESSAGES") == "C.UTF-8"
    assert i18n._localedir == "/orig/locale"

    monkeypatch.delenv("LANGUAGE", raising=False)
    monkeypatch.delenv("LC_MESSAGES", raising=False)
    monkeypatch.setattr(i18n, "_localedir", None)
    snap_unset = _snapshot_i18n_state()
    try:
        i18n.bind(str(tmp_path))
        i18n.set_language("de_DE.UTF-8")
        assert os.environ["LANGUAGE"] == "de_DE:de"
        assert os.environ["LC_MESSAGES"] == "de_DE.UTF-8"
        assert i18n._localedir == str(tmp_path)
    finally:
        _restore_i18n_state(snap_unset)

    assert "LANGUAGE" not in os.environ
    assert "LC_MESSAGES" not in os.environ
    assert os.environ.get("LANG") == "C.UTF-8"
    assert i18n._localedir is None


def test_language_candidates_include_chinese_scripts():
    assert i18n.language_candidates("de_DE.UTF-8") == ["de_DE", "de"]
    assert i18n.language_candidates("zh_CN.UTF-8") == ["zh_CN", "zh_Hans", "zh"]
    assert i18n.language_candidates("zh_TW.UTF-8") == ["zh_TW", "zh_Hant", "zh"]
    assert i18n.language_candidates("C.UTF-8") == []


# ── POTFILES and the template ────────────────────────────────────────────────

def test_every_path_in_potfiles_exists():
    listed = update_pot.listed_files()
    assert listed, "po/POTFILES is empty"
    missing = [path for path in listed if not (ROOT / path).is_file()]
    assert missing == [], "po/POTFILES names files that are not in the tree"
    assert len(listed) == len(set(listed))


def test_potfiles_lists_every_source_that_can_hold_a_string():
    """A new page or template is in POTFILES, or its strings never reach a
    translator. Regenerate with `python3 po/update-pot.py`."""
    assert (PO / "POTFILES").read_text() == update_pot.potfiles_text()
    listed = set(update_pot.listed_files())
    for must in ("bootc_installer/defaults/qr_companion.py", "bootc_installer/utils/phone_companion.py",
                 "bootc_installer/views/recovery_key.py", "bootc_installer/gtk/recovery-key.blp",
                 "bootc_installer/gtk/window.blp", "data/org.bootcinstaller.Installer.desktop.in"):
        assert must in listed, must


def test_every_language_in_linguas_has_a_catalog():
    languages = (PO / "LINGUAS").read_text().split()
    assert languages
    assert sorted(languages) == sorted(p.stem for p in PO.glob("*.po"))


def test_the_template_has_the_strings_the_old_one_never_saw():
    msgids = {msgid for _ctxt, msgid, _plural in update_pot.messages(PO / f"{i18n.DOMAIN}.pot")}
    for msgid in (
        # the password strength labels and the disk page strings of #311
        "Weak", "Fair", "Good", "Strong", "Btrfs (with subvolumes)",
        "LVM volume group: %s", "LVM physical volume: %s",
        # the phone companion page and its form
        "Set Up From Your Phone", "Phone Setup Unavailable", "Confirm Password",
        "Show passwords", "The passwords do not match.",
    ):
        assert msgid in msgids, msgid
    assert any("recovery key" in m.lower() for m in msgids)
    assert not any("Vanilla" in m for m in msgids), "a string of the project this was forked from"


def test_unicode_punctuation_msgids_use_literal_characters():
    affected = (
        "Weak — make it longer or more complex",
        "Fair — consider making it longer",
        "Downloading… (%s of %s parts)",
        "Downloading system image…",
        "Compressing…",
        "Optimizing drive…",
        "Stopping the installation…",
    )
    sources = (
        ROOT / "bootc_installer/defaults/encryption.py",
        ROOT / "bootc_installer/views/progress.py",
    )
    source_text = "\n".join(path.read_text(encoding="utf-8") for path in sources)
    template = PO / f"{i18n.DOMAIN}.pot"
    template_text = template.read_text(encoding="utf-8")
    msgids = {msgid for _ctxt, msgid, _plural in update_pot.messages(template)}

    for msgid in affected:
        assert f'_("{msgid}")' in source_text, msgid
        assert msgid in msgids, msgid
    escaped_unicode = re.compile(r"\\u20[0-9a-fA-F]{2}")
    assert not escaped_unicode.search(source_text)
    assert not escaped_unicode.search(template_text)


def test_no_translatable_string_is_an_f_string():
    """An f-string is filled in before the lookup, so it never matches a
    catalog; and whether xgettext extracts it depends on the gettext version.
    Write `_("... {key} ...").format(key=key)`."""
    offenders = []
    for path in sorted((ROOT / "bootc_installer").rglob("*.py")):
        for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"))):
            if (isinstance(node, ast.Call) and isinstance(node.func, ast.Name)
                    and node.func.id in ("_", "N_", "C_", "NC_")
                    and any(isinstance(arg, ast.JoinedStr) for arg in node.args)):
                offenders.append(f"{path.relative_to(ROOT)}:{node.lineno}")
    assert offenders == []


def test_the_recipe_error_translations_are_not_obsolete():
    template = update_pot.messages(PO / f"{i18n.DOMAIN}.pot")
    german = update_pot.messages(PO / "de.po")
    for msgid in ("Recipe is missing the '{key}' key", "Step {step_key} is not a dictionary"):
        assert ("", msgid, "") in template, msgid
        assert ("", msgid, "") in german, msgid


def test_the_named_strings_are_wrapped_at_their_source():
    user = (ROOT / "bootc_installer/defaults/user.py").read_text()
    for label in ("Weak", "Fair", "Good", "Strong"):
        assert f'_("{label}")' in user
    disk = (ROOT / "bootc_installer/defaults/disk.py").read_text()
    assert '"LVM volume group: " +' not in disk and '"LVM physical volume: " +' not in disk
    assert '_("Btrfs (with subvolumes)")' in disk


def test_translations_survived_the_new_template():
    """The .po files were merged, not thrown away."""
    de = (PO / "de.po").read_text(encoding="utf-8")
    assert len(re.findall(r'^msgstr "[^"]', de, flags=re.MULTILINE)) > 50
    assert 'msgid "Next"' in de


def test_the_template_is_current():
    """The same check CI runs (`python3 po/update-pot.py --check`): the
    messages in the template are the messages in the tree."""
    if shutil.which("xgettext") is None or update_pot.missing_its_rules():
        pytest.skip("needs gettext, appstream and libglib2.0-dev; the UI job in "
                    "python-test.yml runs this check where they are installed")
    result = subprocess.run([sys.executable, str(PO / "update-pot.py"), "--check"],
                            capture_output=True, text=True)
    assert result.returncode == 0, result.stderr

def test_right_to_left_locales():
    rtl = ("ar_EG.UTF-8", "he_IL.UTF-8", "fa_IR", "ur_PK", "yi_US.UTF-8", "ug_CN",
           "ps_AF", "sd_IN", "pa_PK.UTF-8", "ks_IN.UTF-8")
    ltr = ("en_US.UTF-8", "de_DE", "pa_IN", "ks_IN@devanagari", "sd_IN@devanagari", "", "C.UTF-8")
    assert [c for c in rtl if not i18n.is_rtl(c)] == []
    assert [c for c in ltr if i18n.is_rtl(c)] == []


# ── finished catalogs ────────────────────────────────────────────────────────

# A language is added here once its catalog is finished (#734). The floor is
# below 100% so that a change that adds an English string does not have to
# bring its translations with it.
FINISHED_LANGUAGES = ("de", "es", "fr", "pt_BR", "zh_Hans")
FINISHED_FLOOR = 0.9

_PLACEHOLDER = re.compile(r"%(?:\(\w+\))?[-+#0-9.]*[sdif]|\{\w*\}")


def _same_placeholders(msgid, msgstr):
    """A named or numbered placeholder may move; `%s`, `%d` and `{}` are
    filled in order, so they keep theirs."""
    def split(text):
        found = _PLACEHOLDER.findall(text)
        ordered = [p for p in found
                   if p == "{}" or (p[0] == "%" and p[1] != "(")]
        return ordered, sorted(p for p in found if p not in ordered)
    return split(msgid) == split(msgstr)


def _entries(path):
    """(msgid, msgstr, fuzzy) of every live message in a .po or .pot file."""
    for block in path.read_text(encoding="utf-8").split("\n\n"):
        values, key, fuzzy = {}, None, False
        for line in block.splitlines():
            if line.startswith("#"):
                fuzzy = fuzzy or (line.startswith("#,") and "fuzzy" in line)
            elif line.startswith('"'):
                values[key] += ast.literal_eval(line)
            else:
                key, _, rest = line.partition(" ")
                values[key] = ast.literal_eval(rest)
        if values.get("msgid"):
            yield values["msgid"], values.get("msgstr", ""), fuzzy


@pytest.mark.parametrize("language", FINISHED_LANGUAGES)
def test_a_finished_catalog_stays_translated(language):
    """gettext shows English for an untranslated and for a fuzzy message."""
    translated = {msgid for msgid, msgstr, fuzzy in _entries(PO / f"{language}.po")
                  if msgstr and not fuzzy}
    template = {msgid for msgid, _msgstr, _fuzzy in _entries(PO / f"{i18n.DOMAIN}.pot")}
    assert len(template & translated) / len(template) >= FINISHED_FLOOR


@pytest.mark.parametrize("language", FINISHED_LANGUAGES)
def test_a_finished_catalog_keeps_the_placeholders(language):
    """`msgfmt --check` only looks at messages flagged as a format string."""
    wrong = [msgid for msgid, msgstr, fuzzy in _entries(PO / f"{language}.po")
             if msgstr and not fuzzy and not _same_placeholders(msgid, msgstr)]
    assert wrong == []


@pytest.mark.parametrize("msgid, msgstr, same", [
    ("{path}: {error}", "{error} ({path})", True),
    ("%(used)s of %(total)s", "%(total)s, %(used)s", True),
    ("{0} of {1}", "{1}, {0}", True),
    ("%s has %d", "%s: %d", True),
    ("%s has %d", "%d: %s", False),
    ("{} of {}", "{}", False),
    ("{path}: {error}", "{error}", False),
    ("{path}", "{chemin}", False),
    ("{path}", "{path} {path}", False),
])
def test_only_named_placeholders_may_move(msgid, msgstr, same):
    assert _same_placeholders(msgid, msgstr) is same
