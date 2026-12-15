# Pantheon frontend: audit against pantheon-gui-spec

Independent audit of `frontends/pantheon/` (commits 5039d2bd, c4fe6bd7,
f461dfc3) against pantheon-gui-spec `main` (2026-12 research): `SKILL.md`,
`skills/pantheon-audit`, `skills/pantheon-look-and-feel`,
`reference/core-app-conventions.md`, `tokens/theme-metrics.md`,
`skills/toolkit-targeting`, `skills/header-bar-menus`,
`skills/dialogs-feedback`, `components/`. The port source is `frontends/xfce`.

Method: read the sources and the diff to XFCE; `scripts/lint-app.sh`; the
Granite 7.9.0 `meson.build` tree read at the tag; the unit suite under Granite
7.4 (the Ubuntu 24.04 debs) with `xvfb-run`; a diff of the CI wiring against
every XFCE reference. Nothing was rendered under the elementary theme, so a
claim about how a widget looks is "unverified" unless stated. Status:
**fixed** (in this branch, with a test where one could be written), **open**.

Counts: HIGH 0, MEDIUM 6 (3 fixed, 1 partly), LOW 11 (3 fixed), spec bugs 5.

## Findings, ranked

### MEDIUM

**M1. Network settings never open on elementary OS (port bug). Fixed.**
`core.py` `NETWORK_TOOLS` was XFCE's list (`nm-connection-editor`,
`gnome-control-center`, `systemsettings`, `cosmic-settings`): none exists on
elementary OS, so the confirm page's offline help (#301) found no tool and said
so. The spec opens a Settings pane through its `settings://` URI
(`skills/dialogs-feedback`, `Granite.SettingsUri`). Now
`("gio", "open", "settings://network")` is the last entry (it is last because
`gio` exists everywhere and would shadow the others). Test:
`tests/test_offline_help.py::test_pantheon_has_only_its_settings_uri`.
Unverified: that elementary OS 8's Settings handles `settings://network`
through `gio open` (the spec shows `AppInfo.launch_default_for_uri`, which is
what `gio open` calls).

**M2. Page titles carry two `title-N` classes under Granite 7.9 (Flatpak). Fixed.**
`ui.py` `header_label()` added `title-2` to a `Granite.HeaderLabel`. From 7.7
the widget itself gets `title-4` (its `size` default, `HeaderLabel.vala`
`update_size`), so the Flatpak (7.9.0) had `title-2 title-4` on one widget and
the stylesheet order decided the size; Ubuntu's 7.4, which the tests use, has
no such default, so CI could not see it. Now one `title-N` is kept. Test:
`tests/test_ui.py::test_a_header_label_has_one_title_class` (passes on 7.4; the
7.9 case is by reading `HeaderLabel.vala`, not run).

**M3. Nested-loop `ask()` was not re-entrant and acted on stale state. Fixed.**
`app.py` `_confirm_cancel` / `_on_delete` / `request_cancel` (about lines
470-560) run `gates.run_dialog()`, a nested `GLib.MainLoop`. (a) A second
close request (Alt+F4, the window's close button) while the cancel question was
up opened a second nested loop and a second dialog on top. (b) The IO watches
and `child_watch` keep running inside the nested loop, so fisherman can exit
while "Cancel the installation?" is open; answering "Cancel installation"
then called `cancel_install()` on a finished install and set
`_cancel_requested`, with the done page already shown. Now a `_asking` flag
refuses a second question, and `request_cancel` re-checks that an install
still runs (and the window is not closing) after the answer. Tests in
`tests/test_cancel_autoinstall.py`.
Verified and fine (no change): `_install_pid` is cleared by `_on_exit` before
the loop can resume, so `terminate_process_group` after the answer cannot
signal a recycled pid; the destructive button is never the default and
Escape / close-request answers `DELETE_EVENT` (treated as "keep installing");
destroying the main window does not destroy a transient modal dialog in GTK4
(checked empirically), so the nested loop is not orphaned. Residual, open:
`run_dialog` has no timeout, and the progress page's pipe watches stay on
their handlers if the window is destroyed during the loop (`_closing` guards
`_on_exit` only). A GTK4-native fix is to answer through callbacks instead of
a nested loop (`Gtk.AlertDialog`-style), at the price of splitting
`confirm_advance()`'s synchronous contract; left as an installer tradeoff.

**M4. The elementary stylesheet module is built but nothing selects it. Fixed (58f7f236), unrendered.**
`ui.select_stylesheet()` now sets `gtk-theme-name` to `io.elementary.stylesheet.blueberry`
when the current theme lacks the `io.elementary` prefix, is not high-contrast and the
theme is installed: the rule elementary's Videos uses (spec `reference/core-apps/videos.md`).
Tested for the decision functions only; the look under the theme is not rendered.
Original finding:
`flatpak/elementary-stylesheet.json` installs `io.elementary.stylesheet.*` into
`/app/share/themes`, and `DESIGN.md` says the installer "follows the Pantheon
stylesheet". `Granite.init()` (7.9.0 `lib/Init.vala`) loads Granite's own CSS
and the colour-scheme tracking, not a GTK theme, and the GNOME runtime's GTK
theme stays Adwaita. So inside the Flatpak on a non-elementary host the look
is Adwaita-shaped with Granite widgets; on an elementary host with the Flatpak
the app does not inherit the host theme either unless the portal/`GTK_THEME`
does. Fix sketch: either set `Gtk.Settings:gtk-theme-name` to
`io.elementary.stylesheet.blueberry` (or the accent) in `ui.init()` when
`core.IN_FLATPAK`, or drop the module and state in `DESIGN.md` that the
Flatpak is the portable build and the native package is the Pantheon look.
Unverified (not rendered). 
**M5. Flatpak runtime 49 while the GNOME frontend is on 50. Deferred (consistent with XFCE).**
Deferred: 49 matches XFCE, and moving to 50 needs `shared/ci/frontends.json`
(`flatpak-builder-image`), which is outside this frontend. Move XFCE and Pantheon together.
`flatpak/org.tunaos.InstallerPantheon.json:4` is `org.gnome.Platform//49`;
`shared/ci/frontends.json` pins the `gnome-49` builder image (as XFCE);
`flatpak/org.bootcinstaller.Installer.json` and `.github/workflows/flatpak.yml`
use 50. Not a bug: the builder-image table offers `gnome-49`/`gnome-50`, the
two stay in step (`shared/ci/frontend_table.py` ties image and manifest), and
Granite 7.9.0 needs only GTK >= 4.12 (49 ships 4.20; Granite defines
`GTK_4_20` itself). But it means two runtimes to keep patched and the
spec's own advice (`skills/toolkit-targeting`) is the elementary runtime 9.1,
which the CI cannot pull. Fix sketch: move both Python GTK4 frontends to 50
together when XFCE (GTK3) is moved, so the three share a builder layer.

**M6. Test hold-outs that outlive their reason. Partly fixed.**
`tests/unit/test_walkthrough_strict.py` kept only frontends with a committed
`docs/walkthrough/<name>` dir: a deleted XFCE capture would have dropped out
silently. Now only `pantheon` may lack one (`NOT_CAPTURED_YET`). Open:
`tests/unit/test_parity_features.py::_pending` blanks Pantheon's feature cells
("no (pending its first capture)") until `docs/walkthrough/pantheon` exists, so
`features.json` claims are unchecked for now; remove the hold-out after the
first run of `screenshots-pantheon.yml` on `dev` (the test itself asserts only
Pantheon can be pending). Nothing was skipped or loosened to turn a test green
otherwise: the 60-file test diff is fixture lists, counts (five to six) and
the Pantheon rows; `shared/ci/published_freshness.py` and `test_ci_*` add
`pantheon` to each expectation; `tests/unit/test_shared_python_package.py` was
parametrised over XFCE and Pantheon rather than copied.

### LOW

- **L1. `_gate_body` defined twice** (`gates.py`, port slip; XFCE has one).
  Fixed.
- **L2. `org.freedesktop.Accounts` in `finish-args` is unused** (nothing in the
  tree or `bootc_shared` calls it; XFCE has no such line). Fixed. The remaining
  `--device=all`, `--filesystem=host`, `--talk-name=org.freedesktop.Flatpak`
  are the XFCE set and are installer tradeoffs below.
- **L3. The doc-reference check failed on `po/tuna-installer-pantheon.pot`** in
  `docs/PARITY.md`; the allowlist had only the XFCE twin. Fixed
  (`tests/unit/doc_references_allowlist.txt`).
- **L4. No mnemonics.** Core apps write `_Cancel` / `_Delete` with
  `use_underline` (`reference/core-apps/photos.md` 50). Every button here is a
  plain label, and `i18n` keys are the literal. Adding them changes every
  msgid, the `.pot`, `fr.po` and the accessible-name contract
  (`shared/flow/screens.yaml` names buttons exactly). Open; low value for a
  wizard that is mostly Back / Next.
- **L5. No keyboard accelerators and so no accelerator tooltips.** The window
  has no Ctrl+Q / Esc and `ui.icon_button(..., accel=)` is used (tour.py:60) with
  no accel. `reference/core-app-conventions.md` 2 and 5: Ctrl+Q in 9 of 13 apps;
  a quit mid-install must go through `ConfirmExitDialog` anyway, which
  `close-request` already does. Open; add `app.quit` on Ctrl+Q if wanted.
- **L6. Title Case buttons are mixed.** `DESIGN.md` says Title Case; the
  strings are `Continue anyway`, `Power off`, `Firmware setup`, `Continue
  installing`, `Cancel installation`, `Erase everything`, `Try again`, `Not now`,
  `View install log`, `Restart now` (`gates.py`, `pages_run.py`). The first
  three are accessible names fixed by `shared/flow/screens.yaml`
  (`buttons: [Continue anyway, Power off, Firmware setup]`) that the e2e
  harness matches, so the spec rule loses to the shared contract there. The
  rest could be Title Case; changing one msgid touches `.pot`, `fr.po` and
  `tests/test_atspi_names.py`. Open.
- **L7. Done page shows `Close` and `Not now` side by side**, both closing the
  window (`pages_run.py` 464-470). Same in XFCE. Open; one of them can go.
- **L8. Literal off-scale numbers.** `pages_start.py:390-391` (`margin 4`),
  `pages_start.py:398` and `pages_setup.py:112` (start margin 28 / 26, the radio
  label indent), `pages_setup.py:445` and `tour.py:81` (`spacing=2`). 2 occurs in
  core apps; 4 does not (`core-app-conventions.md` 1). The 26/28 indents are
  the width of a radio button and align the helper line under its label:
  a tradeoff. Fix for the 4: use 3 or 6.
- **L9. `ui.message_dialog()` and `ui.dialog_content()` are not used by the
  product code**; `gates._AskDialog` builds `Granite.MessageDialog` itself.
  `DESIGN.md` names `ui.message_dialog` as the way, so the doc and the code
  disagree (the helper is covered by `test_ui.py` only). Open; either route
  `_AskDialog` through it or delete it.
- **L10. QR code is not in the Flatpak** (`qrcode` is not a module of the
  manifest), so `qr_available()` hides the button there. Fixed (2b00eb05): pinned
  `python3-qrcode` wheel (8.2, sha256), test in `tests/test_flatpak_manifest.py`.
  Not built here (no Flatpak build). XFCE still has the gap.
- **L11. Metainfo has no `<release>` and no `<translation type="gettext">`**,
  and its screenshot URLs name files that exist only after the first
  `screenshots-pantheon.yml` run (the lint WARNs). Fine while it is not for
  AppCenter; add both before any Flathub-style listing.

### CI wiring: XFCE references with no Pantheon counterpart (open)

Compared by `git grep -il xfce` against `git grep -il pantheon` outside the
two trees. Counterparts present and equal in shape: `frontends.json`,
`flatpak-frontends`, `e2e`, `release`, `promote`, `publish-flatpak`, `sbom`,
`walkthrough`, `recipe-compliance` (job, aggregate `needs`, summary loop),
`screenshots-pantheon` (diff to the XFCE one is GTK4 text only), `actions.lock`,
`justfile`, the i18n `templates.py` / `catalogs.py` targets,
`published_freshness.py` (`LOCKFILES`-style table), `flatpak_sbom.py`,
`shared/walkthrough/{aggregate,features,parity_report}.py`.
Missing:

1. Deferred (no test requires it; the change is in `shared/` and a workflow): `.github/workflows/browser-walkthrough.yml` (matrix `[gnome, xfce, niri]`,
   path filters) and `shared/browser/{run.sh,present.py}`: no Pantheon entry.
   XFCE is GTK3 on `broadwayd`; Pantheon is GTK4, which has Broadway too, but
   the harness and `capture-screens.py` of `shared/browser/present.py` are per
   frontend. Decide whether the browser walkthrough is wanted for it.
2. Deferred (`test_shared_flow.py` does not require it; `shared/`): `shared/flow/screens.yaml`, `shared/flow/README.md` and
   `tests/unit/test_shared_flow.py` (`FRONTENDS = {kde, cosmic, niri, xfce}`):
   the per-screen `have/partial/missing` table has no Pantheon column
   (GNOME has none either). The flow is XFCE's, so the statuses are XFCE's.
3. `tests/ui/test_capture_page_text.py::test_the_xfce_harness_has_the_same_guard`
   asserts the visibility guard in XFCE's `_page_text`; Pantheon's harness has
   the same `get_visible()` guard (`capture-screens.py:338-342`) but nothing
   holds it.
4. Docstrings that count "GNOME and XFCE" as the `bootc_shared` users
   (`shared/python/bootc_shared/*.py`, `shared/*/README.md`): stale text only.
5. `.github/workflows/published-freshness.yml` comment, `shared/ci/frontend_tests.py`
   docstring: text only.

No XFCE test was dropped by the port: the three XFCE-only tests of
`frontends/xfce/tests` (window centred and icon, XFCE's own network tool,
XFCE's recipe) have no Pantheon twin; the network one is now
`test_pantheon_has_only_its_settings_uri`; the other two are covered by
`test_navigation.py` / `test_recipe_compliance.py`; `test_data_files.py` and
`test_ui.py` are new.

## Port correctness (what was compared)

Every page class of `frontends/xfce/tuna_installer_xfce/pages.py` exists in
`pages_*.py` (the only additions are `IdDropDown` and two helpers); `core.py`
differs from XFCE in the two imports and a comment, `daemon.py` in the Flatpak
path, `locale.py` not at all. Each gate (RAM, CPU, UEFI), the cancel question,
the exit question, the forced-erase countdown, the recovery key and QR, the
handoff, the poweroff and log dialogs, `--autoinstall`, `--backend=daemon`, the
dry-run, and the tour are present and wired through `PAGE_ORDER`.

Checked and fine:

- Recipe: written to fisherman's stdin only (`spawn_fisherman`), never a file;
  the only file writer is `core.open_install_log()` (0600, redacted).
- fisherman: one resolver, `core.fisherman_command` over
  `bootc_shared.fisherman_host.command`; no other module names the binary
  (`rg` for `/usr/local/bin/fisherman`, `pkexec`, `sudo`: `core.py` only).
- Cancel: the wrapper starts in its own process group (`_child_setup`,
  `os.setpgrp`), `terminate_process_group` signals the group, tolerates a dead
  or missing pid; exit 130 or a signal death after a confirmed cancel is the
  cancelled page (`progress.install_outcome`).
- Recovery key: the log file and the failure tail take `redact_recovery_key`;
  the progress pane redacts against the state's key; only the recovery page
  and the QR dialog hold it. (The key line itself reaches the pane before the
  state has learned the key; `render_event` returns the fixed text for it,
  as in XFCE; `test_recovery_key_log.py` covers the file, and the pane is
  unverified for a raw non-event line that carries a key.)
- Branding: product string only through `core.BRANDING`; no product word in
  any `_()` string or data file. `data/*.desktop`, metainfo and icon say
  "Installer"; `tests/test_data_files.py` enforces it and, as written, only
  looked for `tunaos|bluefin`: widened here to the catalog families and base
  distributions. `tests/unit/test_frontend_sources_name_no_product.py` scans the
  Python.
- Offline: `live` and `offline` come from the probe; an empty image on live
  media; no `additionalImageStores`; the reuse source needs no network.
- Header bar: `Gtk.HeaderBar` with the window title only, no menu button, no
  hamburger icon; 12 px margin / 6 px items via `ui.MARGIN`, `SPACING_*`; no px
  font sizes, no hex colour in the Python (the icon SVG has the elementary
  palette hexes, which is artwork; the QR is black on white by necessity).
- Dialogs: `Granite.MessageDialog` with no title, safe answer default,
  destructive last and styled, verbs not OK; `Granite.Dialog` for custom
  content; no `Gtk.Dialog.run()`; Placeholder descriptions are markup-escaped
  (the 7.9 label uses markup).
- Accessible names: pages, entries, progress bar and log set a `LABEL`;
  `test_atspi_names.py` holds the shared contract.
- Flatpak Granite 7.9.0 module vs its `meson.build` at the tag: needs `gee-0.8`
  (module `libgee`, introspection on), `gtk4 >= 4.12` (runtime 49 has 4.20),
  `valac >= 0.48` (the `vala` SDK extension, `append-path` set), `sassc`
  (module, with libsass), `g-ir-compiler` and `msgfmt` (in the GNOME SDK),
  `-Ddemo=false -Ddocumentation=false`. Nothing is missing; a host build of
  7.9.0 with valac 0.56.16 and GTK 4.24 compiled in the session's scratchpad.
  `--env=GI_TYPELIB_PATH=/app/lib/girepository-1.0` matches the install prefix.
  The `cleanup` of `/bin/granite-7-demo` is a no-op with the demo off.
- Typelib and Python: the GNOME Platform carries GTK4 and PyGObject;
  Granite and Gee typelibs come from the app prefix. The code uses only API of
  7.4 and 7.9 (no `Granite.Box`, `CssClass`, `HeaderLabel.size`).

## Installer tradeoffs (not violations)

- Back / Next in a bottom row, not in the header bar: the wizard idiom of
  elementary's own installer; the header bar carries the title only.
- A step line ("Step 3 of 12 · Time zone"), and Placeholder used for the
  welcome and the end screens although the spec reserves it for empty views:
  the welcome text is long for `H2` description style.
- `--device=all`, `--filesystem=host`, `--talk-name=org.freedesktop.Flatpak`,
  `PolicyKit1`: needed to stage and run fisherman on the host (XFCE's set).
- Window size 800x600, no saved window state (`skills/always-saved`: a wizard
  keeps no state); no Ctrl+Q (see L5); sentence-case contract names (L6).
- Not for AppCenter: AI-assisted code (`Assisted-by:`), no AppCenter metainfo,
  Python instead of Vala + Meson (`AGENTS.md` decision 1, 2).
- The recovery key can be copied to the clipboard: the person asked for it.

## Spec lint (`scripts/lint-app.sh frontends/pantheon`): false results

Round 2 (56902f2e): the `dialog-run` FAIL (gates.py docstring) and the
`i18n-ellipsis` WARN (i18n.py docstring) were prose and are reworded. Newer
lint: 3 FAIL, 5 WARN before; 2 FAIL (meson, runtime), 4 WARN after.

Result: 2 FAIL, 5 WARN. Both FAILs are by design (no `meson.build`; runtime is
not `io.elementary.Platform`); the WARNs are `broad permission` (real,
tradeoff), `no <release>`, `no <translation>`, `po/ without POTFILES`
(false positive: gettext template is generated, `po/*.pot`), `runtime-version
is not 9.1`.

Spec bugs:

1. **False negative, all Python.** `src_grep` only reads `*.vala *.vapi *.ui
   *.blp`; every source rule reports `ok ... (none)` on a Python app. Proved by
   a probe file with `Gtk.Box(spacing=16, margin_top=8)`, `"#ff0000"`,
   `dlg.run()`, `get_style_context()` and a hamburger icon name: the lint
   printed `ok` for all of them. The `ok` for hex colours, hamburger icons and
   8/16/32 spacing in this report is therefore vacuous; the manual `rg` pass
   above stands in for it. Fix: add `--include='*.py'` (and `*.js`, `*.rs`).
2. **GTK4 rules are gated on `meson.build`**: `gtk=none` without one, so the
   `run ()`, `get_style_context`, `STYLE_CLASS_*` and `Granite.Widgets` rules
   never run on a non-Meson app. Fix: fall back to detecting `gi.require_version
   ("Gtk", "4.0")` / `Gtk 4` imports.
3. **`po/ without POTFILES` is a false positive** for gettext apps that
   generate the template from Python (`po/<domain>.pot` exists); accept a
   `.pot`.
4. **The Granite-init check is Vala-only** (`Granite\.init *\(` with
   `--include='*.vala'`); a Python `Granite.init()` is not seen.
5. **`runtime-version is not 9.1` and `FAIL ... not io.elementary.Platform`**
   have no way to say "a documented exception": a `# lint: runtime-exception`
   marker or `--allow-runtime` would let a third-party installer stay green
   without hiding the check for AppCenter apps. Also the `<release>` WARN
   fires for apps that are not for AppCenter.
