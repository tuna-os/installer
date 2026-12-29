"""Live "Install this system" with an image the catalog does not have (#717).

A catalog on the search path that has no leaf for the live image must stop
the install before anything touches a disk (shared/recipe/README.md). The
window and page methods run on stand-ins: the refusal needs no widgets.
"""

import json
import types

import pytest
from bootc_shared import catalog as shared_catalog

from tuna_installer_pantheon import app, core, pages

KNOWN = "registry.example/os/atlas:stable"
UNKNOWN = "registry.example/os/other:latest"
OPERATOR = {"imgref": UNKNOWN, "composeFsBackend": False,
            "bootloader": "grub2", "filesystem": "xfs"}


def _text(value=""):
    return types.SimpleNamespace(get_text=lambda: value)


def _machine(monkeypatch, tmp_path, *, system_catalog=True, operator=None):
    path = tmp_path / "images.json"
    if system_catalog:
        path.write_text(json.dumps(
            {"images": [{"name": "Atlas", "imgref": KNOWN}]}), encoding="utf-8")
    monkeypatch.setattr(shared_catalog, "default_search_paths",
                        lambda **_kw: [str(path)])
    recipe = tmp_path / "recipe.json"
    if operator is not None:
        recipe.write_text(json.dumps(operator), encoding="utf-8")
    monkeypatch.setattr(core, "operator_recipe_path", lambda *_a: str(recipe))


def _window(live_image):
    source = types.SimpleNamespace(
        selection=lambda: {"live": True}, live=True, live_image=live_image,
        catalog=core.Catalog())
    setup = types.SimpleNamespace(
        default_filesystem=lambda fs: fs or "xfs", enc_type=lambda: "none",
        subvol_check=types.SimpleNamespace(get_active=lambda: False),
        pass1=_text())
    identity = types.SimpleNamespace(
        hostname=_text("host"), username=_text(), fullname=_text(),
        password=_text(), region_choices=lambda: {})
    disk = types.SimpleNamespace(selected_disk=lambda: {"path": "/dev/vda"})
    win = types.SimpleNamespace(
        pages={"source": source, "setup": setup, "identity": identity,
               "destination": disk},
        _autoinstall_pending=None, _dry_run_source=None,
        _install_running=lambda: False, shown=[])
    for name in ("selected_leaf", "layout_source", "needs_user_creation",
                 "wizard_recipe", "build_recipe", "install_recipe"):
        method = getattr(app.InstallerWindow, name)
        setattr(win, name, method.__get__(win))
    win._show_result = lambda ok, **kw: win.shown.append((ok, kw.get("message")))
    return win


@pytest.mark.parametrize("backend", ["legacy", "daemon"])
@pytest.mark.parametrize("live_image", [UNKNOWN, ""])
def test_unmatched_live_image_launches_nothing(monkeypatch, tmp_path, backend, live_image):
    _machine(monkeypatch, tmp_path)
    launched = []
    monkeypatch.setattr(core, "dry_run", lambda: False)
    monkeypatch.setattr(core, "backend", lambda: backend)
    monkeypatch.setattr(core, "fisherman_argv", lambda: launched.append("argv"))
    monkeypatch.setattr(app, "spawn_fisherman", lambda *a: launched.append("spawn"))
    win = _window(live_image)
    win._start_daemon_install = lambda *a: launched.append("daemon")

    app.InstallerWindow.start_install(win, object())

    assert launched == []
    ((ok, message),) = win.shown
    assert not ok
    assert (live_image or "names no image") in message


def test_matched_live_image_builds_a_recipe(monkeypatch, tmp_path):
    _machine(monkeypatch, tmp_path)
    assert _window(KNOWN).build_recipe()["disk"] == "/dev/vda"


def test_no_system_catalog_builds_a_recipe(monkeypatch, tmp_path):
    _machine(monkeypatch, tmp_path, system_catalog=False)
    assert _window("").build_recipe()["disk"] == "/dev/vda"


def test_explicit_operator_layout_builds_a_recipe(monkeypatch, tmp_path):
    _machine(monkeypatch, tmp_path, operator=OPERATOR)
    assert _window(UNKNOWN).build_recipe()["bootloader"] == "grub2"


@pytest.mark.parametrize("missing", list(OPERATOR))
def test_partial_operator_layout_is_refused(monkeypatch, tmp_path, missing):
    operator = {k: v for k, v in OPERATOR.items() if k != missing}
    _machine(monkeypatch, tmp_path, operator=operator)
    with pytest.raises(shared_catalog.CatalogMatchError):
        _window(UNKNOWN).build_recipe()


def test_unreadable_system_catalog_is_refused(monkeypatch, tmp_path):
    _machine(monkeypatch, tmp_path, system_catalog=False)
    (tmp_path / "images.json").write_text("{", encoding="utf-8")
    with pytest.raises(shared_catalog.CatalogMatchError):
        _window(KNOWN).build_recipe()


def test_confirm_page_shows_the_refusal_and_holds_install(monkeypatch, tmp_path):
    _machine(monkeypatch, tmp_path)
    shown = []

    def label():
        return types.SimpleNamespace(set_text=shown.append, set_visible=lambda _v: None)

    hidden = types.SimpleNamespace(set_visible=lambda _v: None)
    page = types.SimpleNamespace(
        win=_window(UNKNOWN), refused=[], refused_label=label(),
        plan_generation=0, source_generation=0, refused_generation=0,
        plan={"old": True}, _show_plan=lambda _rows: None,
        _show_source=lambda _rows: None, _show_summary=lambda _rows: None,
        reuse_box=hidden, _set_net=lambda *_a: None,
        net_ok=True, source_blocked=False, reuse_selected=False, reuse_problems=[])
    for name in ("_fill", "_show_catalog_refusal"):
        method = vars(pages.ConfirmPage).get(name)
        if method:
            setattr(page, name, method.__get__(page))
    page._update_reuse = lambda _recipe: pytest.fail("probed for a refused image")

    pages.ConfirmPage.on_enter(page)

    assert UNKNOWN in shown[-1]
    assert page.plan is None
    assert not pages.ConfirmPage.can_continue(page)
