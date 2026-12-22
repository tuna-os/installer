# XFCE frontend: Xfce conventions audit (2026-12)

Audited: `frontends/xfce/` at `origin/dev` (branch `audit/xfce-2026-12`).
Spec: `xfce-gui-spec` (main, 2026-12 research pass; `skills/hig-audit`,
`skills/xfce-look-and-feel`, `reference/core-app-conventions.md`,
`reference/version-status.md`, `tokens/`). Xfce has no formal HIG; the spec
derives its rules from wiki pages and the core apps, and so does this audit.
Target is GTK 3.24 (Xfce 4.20, 4.22 pre-freeze 2026-12-15).

Read first and **not** counted as defects (documented decisions): the plainest
frontend, no libadwaita, follows the system GTK theme, the trawl line (and its
`#2EC4B6`) as the whole brand budget (`DESIGN.md`); own wizard window instead
of `GtkAssistant`; PyGObject on the `org.gnome.Platform` runtime; Back/Next
bar hidden on progress and done; visible-by-default log; branding copy owned
by `shared/branding`.

Method and honesty notes:

- Tests: the host has no GTK3 typelib, so the GTK tests were run in a throwaway Fedora container (GTK 3, PyGObject, Xvfb, pytest; no `fisherman` submodule). Result before and after the fixes is identical: 453 passed, 1 skipped, 4 failed (`test_logo.py` x3, `test_new_pages.py::TestEulaPage::test_unreadable_eula_offers_power_off`), the same four fail with the pristine `pages.py` of `origin/dev` (cause not investigated; likely the container's icon theme and user).
- `scripts/lint-app.sh frontends/xfce` was run first (result in section 5).
  `check-icons.sh` was run through it. `desktop-file-validate` and
  `appstreamcli validate --pedantic --no-net` were run on `data/`.
- GUI findings come from reading the code; nothing here was checked with Orca, accerciser or on a real Xfce session
  (X11 or `startxfce4 --wayland`).
- Severity (the spec's scale): **should** = deviates from a spec rule or
  convention that core apps follow; **nice** = polish or advisory;
  **blocker** = none found (the spec reserves it for lost features).

Counts: blocker 0, should 7, nice 9, installer tradeoffs 8.

## 1. Findings (violations)

| # | Sev | Where | Problem | Spec | Fix sketch | Status |
|---|-----|-------|---------|------|-----------|--------|
| 1 | should | `data/org.tunaos.InstallerXfce.desktop:3-4`, `data/org.tunaos.InstallerXfce.metainfo.xml:9,10,14,16,23` | Product name hardcoded in launcher and AppStream (`Install TunaOS`, `Set up TunaOS`, prose). Repo rule: nothing in the tree names a product (`AGENTS.md` "Branding"). The KDE and COSMIC audits found the same. | repo rule; `skills/packaging` (desktop `Name`: "Application Name" or "Name FunctionalDescription") | Neutral names (`System Installer`, `Install the operating system on this computer`). `<developer>` stays: it names the organisation, not the product. A distro that wants its own launcher text overrides the `.desktop` in its image. | fixed (commit `fix(xfce): launcher and metainfo ...`) |
| 2 | should | metainfo `<url type="bugtracker">`, `<url type="vcs-browser">` (lines 76-78) | Point at `tuna-os/tuna-installer-xfce`, which no longer exists (`ROADMAP.md:9`, `README.md:2`). | n/a (repo drift) | `tuna-os/bootc-installer` issues and tree. | fixed (commit `fix(xfce): launcher and metainfo ...`) |
| 3 | should | metainfo `<screenshots>` (lines 44-62) | Four image URLs on the dead repo, `main` branch, and the file names are stale: `03-destination.png`, `04-setup.png`, `07-progress.png` are now keyboard, time zone and EULA. The comment names `.github/workflows/screenshots.yml`, now `screenshots-xfce.yml` at the repo root. | AppStream spec; `skills/packaging` | URLs to `bootc-installer/dev/frontends/xfce/docs/screenshots/` with the current names (`01-welcome`, `10-destination`, `12-setup`, `15-progress`). | fixed (commit `fix(xfce): launcher and metainfo ...`) |
| 4 | should | `.desktop` | No `StartupNotify=true` (lint note; `skills/wayland-x11` rule 7: needed for activation tokens). `Categories=System;` without `GTK;` (packaging table). No `StartupWMClass`: window class on X11 is derived from the program name (`tuna-installer-xfce`), the desktop id is `org.tunaos.InstallerXfce`, so a panel launcher or task button may not group with the window. | `skills/packaging`, `skills/wayland-x11` | Add `StartupNotify=true`, `Categories=GTK;System;`. `StartupWMClass` needs the real `WM_CLASS` from a running X11 session: left unset and listed as open (spec bug 6). | `StartupNotify` and `GTK` fixed (commit `fix(xfce): launcher and metainfo ...`); `StartupWMClass` open |
| 5 | should | `tuna_installer_xfce/pages.py:1818` | `logview.modify_font(Pango.FontDescription("monospace 9"))` on top of `monospace=True`: hard-coded 9 pt ignores the user's monospace font size and large-text setting; `modify_font` is deprecated since GTK 3.16 (lint does not flag it). Theme/system fonts are the documented rule (`DESIGN.md`: "System UI font throughout ... monospace alias"). | `skills/xfce-look-and-feel` step 5; `skills/accessibility` | Drop the call; `monospace=True` already selects the system monospace font. Same for `pages.py:2010` (`monospace 11` on the recovery key label), which needs a CSS-free fix (`Gtk.Label` has no `monospace` property): keep, but note as open. | `:1818` fixed (commit `the log pane uses the system monospace font`); recovery key label fixed (5026646e) |
| 6 | should | `pages.py` labels beside entries (`:984-987`, `:1139-1140`, `:1148-1171`, `:1019` fs row) | `Gtk.Label` next to an entry has no label-for relation or mnemonic widget; names are patched by `a11y_name`, and some differ from the visible text ("User name" vs "Username", "Passphrase" vs "Passphrase"+"Confirm"). Orca cannot follow the label to the control and a "label in name" check fails. | `skills/accessibility`: "Label-for-control relations: `gtk_label_set_mnemonic_widget`" | `label.set_mnemonic_widget(entry)` on every label/entry pair (adds the ATK `labelled-by` relation without changing text). | fixed (commit `labels beside entries name them`) |
| 7 | should | Whole UI (`app.py:186-187`, `gates.py`, `pages.py` buttons) | No mnemonics anywhere: `Back`, `Next`, `Cancel`, `Close`, `Continue anyway` are `Gtk.Button(label=...)` without `use_underline`/`_`. Xfce dialogs expose Alt+letter for every button. Keyboard path still works (Tab, Enter on the default, Esc on dialogs), so this is "should", not "blocker". Fix touches every msgid and `fr.po`, and the `test_atspi_names.py` label matching (`button.get_label()`), so it was not done blind. | `skills/keyboard-accelerators` ("mnemonics on every menu title and item"), `skills/accessibility` | `_("_Back")` with `use_underline=True`, a translator comment, regenerate `.pot`/`fr.po`; the accessible name already strips the underscore, but update tests that read `get_label()`. | partly fixed (2e4b5a61): Back, Next, Cancel, Close and Restart wait for translator-added underscore msgids |
| 8 | should | `trawlline.py` (no high-contrast branch) vs `DESIGN.md` "Quality floor" | `DESIGN.md` promises "High-contrast themes: the trawl line falls back to theme foreground color when the theme requests it." The code always paints `SONAR`; no check of `gtk-theme-name` or `gtk-application-prefer-dark-theme`. This is a deviation from a documented decision. `#2EC4B6` on a white window is about 2:1, below the 3:1 non-text contrast, so the current knot ring is weak in light themes (the `Step n of N` label carries the same info, so it is not information loss). | `skills/accessibility` (colour is not the only carrier; high contrast via themes) | In `_draw`, if `Gtk.Settings.get_default().props.gtk_theme_name` contains `HighContrast`, use `fg` for the fill, knots and ring. | fixed (68c917c6) |
| 9 | nice | `tour.py:59-60` | Pager buttons labelled `"<"` and `">"`: not translated, no accessible name or tooltip, so a screen reader says "less" and "greater". | `skills/accessibility` (icon-only buttons need name and tooltip) | `go-previous`/`go-next` icon buttons with `set_tooltip_text` and accessible names; new msgids need `.pot`/`fr.po` regeneration. | fixed (5719b1c2) |
| 10 | nice | `trawlline.py` | The `GtkDrawingArea` has no accessible role or name; AT-SPI reports an unnamed "drawing area" beside the `Step n of N · Title` label. | `skills/accessibility` (custom drawing widgets expose a role/name) | `get_accessible().set_role(Atk.Role.PROGRESS_BAR)` (or mark decorative) and set the name to the step label. | fixed (68c917c6), decorative filler role |
| 11 | nice | `pages.py:567` | `alert.get_accessible().set_role(Atspi.Role.ALERT)` passes an `Atspi` enum to an `AtkObject` method that wants `Atk.Role`; it works only because both enums number ALERT as 2, and works today (checked in a Fedora GTK 3 container), but is the wrong type. | `skills/accessibility` | `Atk.Role.ALERT` with `gi.require_version("Atk", "1.0")`. | fixed (ccf8b82e) |
| 12 | nice | `pages.py:662,973` | Sub-line indent `margin_start(26)` is the radio indicator width plus label gap on one theme; Xfce's own sub-option indent is 12. On Greybird or elementary-xfce the text no longer lines up with the radio label. | `tokens/spacing.md` (indent 12) | Compute the indent from the radio's `get_preferred_size()` or use 12 plus `Gtk.Label` in the radio's own child. | deferred: changes layout of two pages, needs screenshots |
| 13 | nice | `pages.py:1144` (`margin=10`), `:1143` (`margin_top=8`) | Off the 6/12/18 scale (10 is the one value the spec's lint still warns on). Dominant 8 px for button bars and `box.set_spacing(8)` (25 sites in `app.py`, `gates.py`, `pages.py`, `tour.py`) is on the lint allow-list and used by Mousepad, but the wiki says hbox and button boxes use 12. | `tokens/spacing.md` | 10 to 12, 8 to 6. The 8 px bars: change in one sweep with a screenshot re-capture (`screenshots-xfce.yml`) rather than here. | 10 and 8 on the account frame fixed (commit `account frame spacing`); bars deferred (30 lint hits, one sweep with screenshots) |
| 14 | nice | `pages.py:1446` and others | Title Case rule for window titles, group headings and menu text vs sentence-case ("Your account", "Erase the whole disk?", "Install to Free Space" mixes both). Label before a control should end with `:` (`"Hostname"`, `"Passphrase"`), the confirm summary appends `":"` by concatenation (`pages.py:1445`), which French needs a space before. | `tokens/strings.md` | Whole-string msgids with colon (`_("Hostname:")`); not done, it changes every msgid and the French catalog. | deferred: every msgid changes |
| 15 | nice | `pages.py:80,92` | `view-reveal-symbolic` and `view-conceal-symbolic` are GNOME icon names, not in the freedesktop list. Greybird, elementary-xfce and Papirus may not ship them, and on Greybird the button shows `image-missing`. The spec's checker missed them (spec bug 2). | `tokens/icons.md` | Fall back: try the pair, `gtk_icon_theme.has_icon()` else `dialog-password`/`changes-prevent-symbolic`, or a text toggle in the tooltip. | fixed (7b8c0e55), `dialog-password` fallback |
| 16 | nice | `DESIGN.md:64` vs `app.py:_initial_size` | Documented default is 640x520; the code opens at 800x600 (shrunk to the work area). Xfce core apps open about 640x480. Documented-decision drift, not a spec violation. | `reference/core-app-conventions.md` row 10 | Align the doc, or the size. | deferred: the owner's call |
| 17 | nice | `gates.py:67-90` | RAM, CPU and firmware gates are bare `Gtk.Window`s: no window icon (`icon_name`), no Esc, no default button. They are the first thing a person sees on a weak machine. | `skills/xfce-look-and-feel` (dialog defaults) | `win.set_icon_name("org.tunaos.InstallerXfce")`, make Close the default and connect `Escape`. | fixed (22cbe247) |

## 2. Installer tradeoffs (not violations)

| Topic | What the installer does | Why it is acceptable |
|-------|-------------------------|----------------------|
| Toolkit lane | Python + PyGObject, `Gtk.Dialog` and plain widgets; no `XfceTitledDialog`, no libxfce4ui, no `XfceGtkActionEntry`. | The Flatpak runtime is `org.gnome.Platform` (the spec says Xfce apps use `org.freedesktop.Platform`) because the GNOME runtime ships GTK3 and PyGObject and the other four frontends share the pipeline. libxfce4ui is not in it. |
| Settings storage | Nothing persisted: no Xfconf, no GSettings. The install log is XDG state (`~/.local/state/tuna-installer/install.log`). Window size is not remembered. | A one-shot wizard has no preferences; the spec's "store size in Xfconf" is for long-lived apps. Also correct that no Xfconf bus access is in the manifest. |
| Menubar and toolbar | A wizard with Back/Next and no menubar or accelerators (lint note "no menubar"). Ctrl+Q does not quit; Alt+F4 and the close button ask first during an install (`app.py:_on_delete`). | A utility window with one linear task; a menubar would be noise. The accelerator gap that matters is mnemonics (finding 7). |
| Preferences | None, so no instant-apply/Close question. | |
| Stock icons | None used (no `gtk-*`); `dialog-warning` is freedesktop. | Clean. |
| Back/Next button order | Back left of Next, Next rightmost and the default; Cancel left of the destructive action in dialogs; Close left of Restart now. | Matches GTK3 on Linux (Cancel/Back left, affirmative right) and Xfce practice. |
| Destructive styling | `destructive-action` on Install, Erase everything, Exit, Cancel installation. | Core apps barely use the class (`core-app-conventions` row 14), but the spec says "do better" for destructive confirmations. Safe default is set on the cancel dialog (`keep_btn.grab_focus`). |
| `dim-label`, `error`, `suggested-action` | Used for secondary text and errors (`app.py:174`, `pages.py:61`). | Greybird and Adwaita both define them; falling back to plain text on a theme that does not is harmless. |
| Flatpak look | Inside the sandbox the GNOME runtime's Adwaita GTK3 theme and icons are used unless the host theme is exposed; the installer then does not look like Greybird. | The live ISO runs the installer natively; the Flatpak is for testing and a store. `--filesystem=host` and `--device=all` are the installer's, not an Xfce rule. |
| Live keyboard layout | `setxkbmap` for the session (`locale.py:157`), with a Wayland-safe fallback (returns False). On Xfce, `xfsettingsd` owns the layout through Xfconf channel `keyboard-layout` (`/Default/XkbLayout`, `/Default/XkbDisable`) and may re-apply it, undoing the pick. The recipe still gets the right layout, which is what the installed system reads. | Documented in `AGENTS.md` (the live-session change is best-effort). Writing Xfconf would need a session bus the Flatpak does not have. |
| Network tool | Tries `nm-connection-editor` first, then GNOME, KDE and COSMIC panels (`core.py:503`). | Right order for an Xfce session; best-effort and says so. |

## 3. Checked and fine

- **Toolkit:** GTK 3.24 only, no libadwaita or GTK4, no `GtkHeaderBar`, no
  `GtkStock`, no `GtkHBox`/`GtkVBox`, no deprecated Xfce API (lint clean).
- **Window chrome:** server-side decoration, plain `Gtk.ApplicationWindow`,
  `icon_name` set, 640x? minimum fits 1024x600 (`_initial_size` clips to the
  work area), page scrolls instead of growing past the screen.
- **Dialogs:** `transient_for` set, modal only with a way out, default focus on
  the safe button of Cancel, cancel left of the action, `Exit Installer?` and
  `Cancel the installation?` name their action.
- **Colour:** the only hex is `SONAR` (documented brand); everything else is
  theme colour or the `error`/`dim-label` classes. Trawl-line neutrals use
  `style.get_color` with alpha, not hard-coded greys.
- **Spacing:** the page frame is `spacing=12, margin=18`; grids are
  `column_spacing=12, row_spacing=6` (settings grid rule); dialog content
  margins are 12; sub-groups use 6; 18 between groups appears at the page level.
- **i18n:** one gettext domain, `i18n.py` binds the C-library domain, whole
  sentences with named `.format()` fields, ellipsis is U+2026 throughout
  (consistent), no "Enable ..." checkboxes, `test_i18n.py` fails on bare
  literals, `po/` template and `fr.po` kept current by tests.
- **Icons:** `dialog-warning` (freedesktop); app icon is reverse-DNS
  `org.tunaos.InstallerXfce` with a scalable hicolor SVG; `Icon=` and
  `icon_name=` agree.
- **Display server:** no `gdk_x11_*`, no `GtkPlug/GtkSocket`, no global grabs;
  `get_primary_monitor()` is `None` on Wayland and the code falls back to
  monitor 0; `window_position=CENTER` is ignored on Wayland, harmlessly. The
  manifest has `--socket=wayland` and `--socket=fallback-x11`.
- **Accessibility:** every page root has the spec accessible name, action
  buttons and entries are named, errors use `error` text (never colour alone),
  recovery key is a selectable label with the key as its accessible text, full
  keyboard path through Tab/Enter, Enter never starts the install on the
  confirm page (`set_default(None)`), password reveal has a tooltip.
  `tests/test_atspi_names.py` covers: the spec name of every page, that named
  actions are sensitive push buttons, done-page buttons by result, the
  recovery-key shape, disk-size text normalisation, and the readiness stamp.
  It does **not** cover: label/entry relations, roles other than push button,
  the trawl line, tooltips, focus order, or the dialogs of `gates.py`.
- **Metainfo:** `appstreamcli validate --pedantic --no-net` passes (only the
  pedantic hints "uppercase in component id" and "releases info missing");
  `desktop-file-validate` is clean; OARS rating, `display_length`, control
  hints and a brand colour are present.
- **Wizard rules:** `Back` hidden where meaningless, `Next` carries the
  branding copy, `Cancel` asks first, the cancel signals the process group.

## 4. Open items (not done, with reason)

- Findings 12 (indent), 14 (strings), 16 (size) and the 8 px bars of 13 stay
  open: layout or msgid changes that need new screenshots.
- `StartupWMClass`: not edited here (the `.desktop` is another change).
  Measured on GTK 3 under Xvfb with no window manager: `WM_CLASS` is
  `"tuna-installer-xfce", "Tuna-installer-xfce"`, so the value is
  `Tuna-installer-xfce`. Not checked on a real Xfce session.
- Not rendered or read by a screen reader: mnemonics, the high-contrast
  colour (pixel read under Xvfb only) and the pager names.
- The 8 px button-bar spacing sweep (finding 13).

## 5. Lint run and spec bugs (feeds back into `xfce-gui-spec`)

`scripts/lint-app.sh frontends/xfce` result: toolkit, deprecated API,
chrome, settings, dialogs, display server, i18n and icons are ok; notes: no
`meson.build`, no menubar, no `StartupNotify=true`. Spec bugs found (item 1 is a false positive, 2-9 other gaps):

1. **False positive, "Hardcoded colours":** `trawlline.py:45,71` flagged for
   `cr.set_source_rgba(fg.red, fg.green, fg.blue, 0.25)`. The colour comes from
   `style.get_color()` (theme foreground); only the alpha is a literal. The
   rule should ignore calls whose first three arguments are not numeric
   literals.
2. **False negative, "Hardcoded colours":** the real hardcode `SONAR = (0x2E /
   255, ...)` (`trawlline.py:10`) is not found: the regexp wants `#rrggbb` or
   `rgb(`. (It is a documented exception here, but the lint cannot tell.)
3. **False negative, "Spacing off the 6/12 scale":** only C call shapes
   (`gtk_box_new`, `gtk_grid_set_*_spacing`, `gtk_widget_set_margin_*`). The
   PyGObject spellings `Gtk.Box(spacing=8, margin=12)`, `.set_spacing(8)`,
   `.set_margin_top(12)`, `Gtk.Grid(column_spacing=..)`, `pack_start(.., 4)`
   are never checked, so `margin=10` and the 25 `spacing=8` sites passed as
   "ok". Python is a first-class lane in the spec.
4. **False negative, "Deprecated API":** `modify_font`, `modify_fg/bg`,
   `override_font`, `override_color`, `get_style_context().get_color()` with
   state (deprecated 3.16/3.24) are not in the list.
5. **False negative, "Strings and i18n":** the call shapes are C only
   (`gtk_label_new ("...")`). PyGObject `Gtk.Button(label="Back")`,
   `Gtk.Label(label="...")`, `set_text("...")` are missed (this repo has its
   own AST test for that).
6. **Checker miss, icons:** `check-icons.sh` reported "2 icon literals" and
   missed `entry.set_icon_from_icon_name(\n Gtk.EntryIconPosition.SECONDARY,\n
   "view-conceal-symbolic" if shown else "view-reveal-symbolic")`
   (multi-line call, conditional expression) and the `Gtk.Image.new_from_icon_name`
   in a `pack_start` line. The two GNOME-only names (finding 15) were
   therefore never checked against the freedesktop list or flagged as non-spec.
7. **Missing checks:** nothing looks at `StartupWMClass` against the window's
   real WM_CLASS (the spec has no rule for it at all; `skills/wayland-x11`
   and `skills/packaging` should say that the desktop file needs it when the
   program name differs from the desktop id, and how to read it with
   `xprop WM_CLASS`); no check that `metainfo` URLs and screenshot names exist;
   no `appstreamcli validate` step in the lint although the packaging skill
   recommends it.
8. **Rule gap, wizard windows:** the "no menubar found" note says "skip if
   single-purpose utility", but the audit skill has no wizard/installer
   section: where Back/Next button order, a single default response,
   `GtkAssistant` vs a custom wizard, and cancel-during-commit belong is not
   written down. `hig-audit` also lists `XfceTitledDialog` as a dialog check
   without a Python/Flatpak-GNOME-runtime exemption: libxfce4ui is absent
   from `org.gnome.Platform`, which `skills/packaging` does not mention.
9. **Contradiction to settle:** `core-app-conventions` row 14 says the
   `suggested-action`/`destructive-action` classes are essentially unused,
   while `xfce-look-and-feel` checklist says "Destructive confirmations:
   action-named button, safe default (do better)". The audit skill should say
   which one a finding is rated against; here `destructive-action` was treated
   as fine.
