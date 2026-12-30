# Niri frontend: Dux HIG audit (2026-12)

Audited against `dux-gui-spec` (main, 2026-12 research pass): `skills/dux-audit`,
`skills/dux-look-and-feel`, `reference/core-app-conventions.md`,
`tokens/design-tokens.md`, `skills/dux-native-ness`, `skills/layer-shell-surfaces`,
`skills/niri-window-rules`. Tree: `frontends/niri/` at `origin/dev` (4c3e3d7d).
UI = `ui/` (QML). `installer/` is the Go backend and has no UI surface.
Findings reference lines **before** the fixes of this audit unless marked "fixed".

Method limits: `scripts/lint-app.sh` run first; `qmllint` available but `quickshell` is not,
so nothing was run in a real compositor. Anything needing a live niri or Quickshell is marked
*unverified*.

## Context that decides what is a finding

| Question | Answer (source) |
|---|---|
| Own Quickshell instance or inside Dux? | Own instance. The Flatpak wrapper runs `quickshell -p .../ui/installer.qml` (`flatpak/org.tunaos.InstallerNiri.json:86`), the README does the same. It is not a Dux plugin and cannot import `qs.DCommon.*`; there is no DCommon on its import path. |
| Window type | `ApplicationWindow` (QtQuick.Controls) toplevel, 800x600 (`ui/installer.qml:24-28`). Not layer-shell, not `FloatingWindow`, not `PanelWindow`. |
| Are the Dank* copies documented? | Yes: `DESIGN.md` "Direction" says components are taken from DMS `dank-qml-common` (`DankButton`, `DankCard`, `DankListItem`, `DankTextField`, `StyledText`) and "when DMS changes, the installer follows it". `Theme.qml` header says the tokens mirror `Style.qml`. |
| Brand budget | `AGENTS.md` "Branding": no product strings in QML; copy comes from the resolver / `copy-defaults.json`. Not audited as a defect. |
| `docs/DESIGN-AUDIT.md` | Pre-dates the Dank* components (it recommended building them); its Niri P1/P2 items are resolved by the current code. Its "decide which app this is" outcome is `DESIGN.md` today. |

## Verdict on the Dank* copies

**Documented decision: yes. Drift: yes, partly. Finding: yes, low severity (N-09, N-10).**
The copies are deliberate and a standalone installer cannot use DCommon, so duplicating is
correct. What is wrong is (a) the names: upstream `Dank*` are deprecated shims and the
canonical names are `DButton`/`DCard`/`DTextField`/`StyledText` (`components/d-widgets.md`),
and (b) the numbers had drifted from Dux (state layers 0.12 vs 0.10, focus ring 2/4 vs 1.5/3,
legacy durations, no reduce-motion, error-label hex literal). (b) is fixed in this branch;
(a) is a rename touching `qmldir`, ~40 call sites, the capture harness and docs, so it is left
as a design decision.

## Findings (severity ranked)

Severity per `dux-audit`: critical = unusable, major = clearly non-native, minor = polish.

### Critical
None.

### Major

**N-01 Overlays are not modal: no focus trap, no Escape, Return still advances (keyboard, a11y).**
`ui/installer.qml:3578` (requirements gate), `:3676` (cancel confirm), `:3730` (tour), `:3800`
(recovery QR). Each is a plain `Rectangle` with a click-eating `MouseArea`. Tab still walks the
page behind it; the global `Return` shortcut (`:1747-1755`) is disabled only for `cancelOpen`,
not for gate/tour/QR, so Enter advances the wizard under an open overlay. Spec: dux-audit cat. 6
(Escape closes transient UI, focus returns on close), look-and-feel rule 11, DESIGN.md "Quality
floor" (every element operable by keyboard; hint bar reflects actual bindings).
*Fixed (79830b35, round 2; not run in Quickshell):* Escape closes the topmost overlay; the page behind is `enabled: false` while one is open (Tab stays in the card); the safe button takes focus; focus returns on close; `Return` is off for every overlay; `DButton`/`DListItem` activate on Enter. The Popup route in the sketch was skipped because `Popup` under Quickshell is unverified.
*Original sketch, kept for the record:* Fix sketch: make each a `Popup { modal: true; closePolicy: CloseOnEscape;
focus: true }` (or set `enabled: false` on the page column while any overlay is open and
`forceActiveFocus()` the primary button; restore focus on close); add the overlay flags to the
`Return` shortcut's `enabled`. The requirements gate must not get Escape (it blocks on UEFI).

**N-02 (fixed 72fefaf5, app-id side) Window identity is probably not the desktop-file id (identity, window rules).** *Unverified*
(no Quickshell here). `data/org.tunaos.InstallerNiri.desktop` has no `StartupWMClass`, and the
launcher is `quickshell -p ...`. The spec's Quickshell-app row (`components/desktop-entry.md`)
sets `StartupWMClass` to the app-id because a Quickshell toplevel does not take its app-id from
the desktop file. Without it, niri `app-id` rules and dock/launcher matching cannot target the
installer. Spec: dux-audit cat. 1, native-ness "Identity". *Round 2:* `//@ pragma AppId org.tunaos.InstallerNiri` was tried as the first line of `ui/installer.qml` and removed: quickshell 0.2.1 rejects it and the installer exits at start. *Still open, other owner:* `data/org.tunaos.InstallerNiri.desktop` needs `StartupWMClass=org.tunaos.InstallerNiri`. The real app-id is still *unverified* on a live niri.
Original sketch: `niri msg pick-window` on
the live image to read the real app-id, then either add `StartupWMClass=` with that value, or
set the app-id in the wrapper (`QGuiApplication::setDesktopFileName` equivalent via
`Quickshell`/`QT_WAYLAND_APPID`-style env, to be verified).

**N-03 (partly fixed 72fefaf5) No documented niri window rule / sizing story for the kiosk case (window rules, sizing).**
`DESIGN.md` says "running fullscreen", but `installer.qml:24-28` opens a plain 800x600 toplevel
with no `visibility`, no `minimumWidth/Height`, and nothing in the repo ships or documents a
`window-rule` (`open-maximized`/`default-column-width`, `min-width 480`). Whether the live image
supplies one is outside this tree (*unverified*). Spec: look-and-feel checklist "Documented niri
window rule snippet"; niri-window-rules "App side: provide a minimum size; ship a documented
snippet". Fix sketch: set `minimumWidth: 480`/`minimumHeight` on the root, add a "niri" section
to `README.md` with the rule for the exact app-id from N-02. *Round 2:* README section "niri window rule" ships the snippet (`open-maximized`, `min-width 480`). *Deferred:* `minimumWidth/Height` in QML, until the 480 px layout check (N-04) can run.

### Minor

**N-04 480 px layout unverified; fixed implicit widths.** `ui/installer.qml:1955,1967,1979`
(`implicitWidth: 300` on the three session `ComboBox`es), `:2509,2530,2540,2552` (300),
`:2727` (260), `DankTextField.qml:20` (320), `width: 96; height: 96` hero circles (`:1830,3005`).
Spec: core-app-conventions "Min window width 480-500", native-ness "Size" (fixed width > 480 is a
port smell). Not run at 480 (no Quickshell); the 300-wide fields inside a label column plus
24 px margins fit 480 on paper but the Account and Session grids were not checked. Fix sketch:
`Layout.fillWidth: true; Layout.maximumWidth: 360` instead of fixed widths; add a capture at
480x600 to `tests/gui/capture-screens.py`.

**N-05 Not following the session's colours.** `ui/Theme.qml:17-41` hard-codes the stock dark
scheme; nothing reads `$XDG_CACHE_HOME/dms/dms-colors.json` or the portal `color-scheme`.
Spec: look-and-feel checklist "Follows dms-colors.json ... falls back to stock", dux-audit cat. 4.
This is a documented choice (`DESIGN.md`: "Dark only, like the live-session shell"; `Theme.qml`
header: "the right baseline for an installer that runs before any of that is configured"), so it
is a tradeoff (T-03), listed here only because the header promises a one-file path to follow
DMS that does not exist yet. Fix sketch if wanted: `FileView { path: cache/dms/dms-colors.json;
watchChanges: true }` in `Theme.qml`, current values as fallback.

**N-06 Legacy motion tokens.** `Theme.qml` `shortDuration 150/mediumDuration 300/longDuration 500`
with `OutCubic`. Spec: design-tokens "Motion" marks these "plugin compat"; new code should use
`expressiveFastEffects 150/expressiveEffects 200` and the spatial curves (500/350 ms with
overshoot). Enter scale 0.92 is not used. Visual-judgement; left. (Reduce-motion gating is
fixed, see F-04.)

**N-07 Fixed sizes and radii outside a Metrics singleton.** Lint-flagged and a few it misses:
step dots `width: 24 : 8`, `height: 8` (`:1792-1793`), radio 20/10/2 (`DankListItem.qml:80-90`),
icon discs 96/56 (`:1830-1836,3005-3011`), hero glyph `font.pixelSize: 40/48` (`:1844,3020`).
Spec: core-app-conventions "Metrics singleton". Fix sketch: add `ui/Metrics.qml` (dot, radio,
hero sizes) built from `Theme`; `fontSizeDisplay` (36) exists for the glyphs.

**N-08 Stock Basic controls mixed with themed ones.** Three `ComboBox` (`:1945,1959,1971`) and the
log `TextArea` (`:2922`) are Qt Quick Controls Basic, themed only through `palette.*`
(`:36-46`), so their shape, height and focus ring differ from `DankTextField`/`DankButton`
(`ComboBox` is not 40/56 high, has no 1.5 px primary ring). Spec: look-and-feel rule 1/5.
Fix sketch: a `DankComboBox` (or the DCommon `DDropdown` look: chip surface, radius 12/16,
popup on `cardSurface`).

**N-09 (fixed d5a8b82b) Dank* names are the deprecated upstream names.** `ui/qmldir`, `ui/Dank*.qml`, ~40 call
sites. Spec: SKILL.md "never deprecated Dank*", lint "Deprecated Dank* widgets". Documented as a
decision in `DESIGN.md` (see verdict); the names are stale as of the D* rename. Fix sketch:
rename `DankButton`->`DButton`, `DankCard`->`DCard`, `DankTextField`->`DTextField`,
`DankListItem`->`DListItem` (no upstream equivalent: grouped-row item) and update
`DESIGN.md`, `qmldir`, `tests/gui`, the QML in `installer.qml`. Done in round 2 as a pure rename (files, qmldir, call sites, tests, DESIGN.md, harness.md). Go tests pass; the QML was not loaded (no Qt here).

**N-10 Prop-API drift from DCommon.** `DankButton` has `tonal`/`destructive`; `DButton` has
`variant` (filled/outlined/tonal) and `danger`; `DankTextField` lacks `labelText`,
`showPasswordToggle`, `leftIconName` (the passphrase pages implement Show/Hide as a separate
button, `:2372`); `DankCard.title` renders in `primary` (Dux card titles are not accent-coloured,
unverified). Fix sketch together with N-09.

**N-11 Accessibility gaps beyond the fixed combo names.** `Accessible.*` appears only in
`Dank*.qml` (7 uses); `installer.qml` sets none. The step dots/step counter, the log
`TextArea` (`:2922`), the QR overlay (a grid of 1000+ `Rectangle`s, no text alternative; the
recovery key itself is shown as text elsewhere) and overlay cards have no role/name. Page
titles are `StyledText`, not headings. Spec: dux-audit cat. 6, native-ness. Fix sketch:
`Accessible.role: Accessible.Heading` on page titles, `Accessible.ignored: true` on the QR
cells and a name on the QR container, `Accessible.name` on the log. *Fixed:* names on every field,
the log, the tour arrows and the QR code, page titles as headings, overlay cards as dialogs
(#753). AT-SPI exposes only part of this (buttons and list rows, no fields or headings):
see `harness.md`.

**N-12 Packaging: broad Flatpak permissions and no `StartupNotify`.**
`flatpak/org.tunaos.InstallerNiri.json:8-12`: `--filesystem=host`, `--device=all`,
`--talk-name=org.freedesktop.Flatpak`. Spec: dux-audit cat. 10 "finish-args minimal". Probably
required (disk probing, `flatpak-spawn --host pkexec` per `AGENTS.md`), so a tradeoff (T-04);
listed because the lint prints `--filesystem=host` as a warning. `--socket=x11` is correctly
absent. Desktop file lacks `StartupNotify=true` (`components/desktop-entry.md` checklist).

**N-13 Font promise vs. packaging.** `Theme.qml` comment says "the Flatpak bundles Inter as the
fallback"; `DESIGN.md` says the fonts are not bundled and `flatpak/*.json` bundles none. The
fallback chain `Google Sans Flex, Inter, sans-serif` therefore ends at the runtime's sans.
Also no read of `dms-typography.json` (spec: design-tokens "Typography"). Fix: correct the
comment (docs), or bundle Inter.

**N-14 Documentation drifted from `Theme.qml`.** `DESIGN.md` token table vs `ui/Theme.qml`:
surfaces `#211F26/#2B2930/#36343B` vs `#211f24/#2b292f/#36343b`; `warning #FFB74D` vs
`#FF9800`; `success #81C995` vs `#4CAF50`; `cornerRadiusXL 24` vs `28`; `cornerRadius 12`
named in table but `cornerRadiusM` in code; `buttonHeightS 40 / M 56` ok; `spacingXXL 32` does
not exist (code stops at `spacingXL 24`); `pressScale 0.96` vs `0.98`; `mediumDuration 250` vs
`300`; `shortDuration 150` ok. *Fixed in this branch*: the DESIGN.md table now matches code.

**N-15 Product strings in packaging metadata.** `data/*.desktop` (`Name=Install TunaOS`,
`Keywords=...tunaos`) and `data/*.metainfo.xml` (name, summary, description, `<developer>`)
name the product although `AGENTS.md` says "Nothing in this tree names a product". Desktop and
AppStream files cannot be resolved at run time, so this is probably an accepted tradeoff
(T-05) but the rule's wording is wider than the practice; not edited (would be a product-string
change in the wrong direction). Decide whether the rule should say "in `ui/` and `installer/`".

### Info / polish

- **N-16** `Return` is a global `Shortcut` that is suppressed for ten named fields
  (`:1747-1755`): every new field must be added by hand. A focused `DankButton`/`DankListItem`
  gets Enter-advance rather than Enter-activate. Prefer `Keys.onReturnPressed` on the page or
  the `default` button pattern. Spec: look-and-feel rule 11 ("Enter activates").
- **N-17** No `?`/`F1` shortcuts help; the hint bar covers Enter/Shift+Enter/Tab only.
- **N-18** No tooltips on Show/Hide passphrase; fine because they are labelled buttons.
- **N-19** `Super`/`Mod` chords: none used (checked). Hint bar uses plain `Enter`, `Shift+Enter`.

## Fixed in this branch (one commit per category)

| ID | Commit | Change |
|---|---|---|
| F-01 | theming | `DankButton.qml:16` hex `#601410` -> new `Theme.errorText`; `stateLayerFocus/Pressed` 0.12 -> 0.10, `focusRingWidth` 2 -> 1.5, `focusRingOffset` 4 -> 3 (design-tokens: 0.08/0.10/0.10, 1.5, 3). |
| F-02 | sizing/tokens | `spacing: 2` x4 -> `Theme.spacingXXS`; `anchors.margins: 12` -> `Theme.spacingM`; dot `radius: 4` -> `height / 2`. |
| F-03 | keyboard/a11y | Escape closes cancel/QR/tour overlays; `Accessible.name` on the three session combo boxes (reuses existing `qsTr` keys, no catalog change). |
| F-04 | motion | `TUNA_REDUCED_MOTION=1` (promised by `DESIGN.md` "Quality floor", implemented nowhere) now zeroes `Theme.shortDuration/mediumDuration/longDuration`. |
| F-05 | docs | DESIGN.md token table corrected (N-14); this file. |

The focus-ring/state-layer values shift screenshots by a hair; the capture job regenerates them.

## Checked and fine

- No `FramelessWindowHint`, no fake title bar, no minimise reliance, no tray, no X11 forcing, no
  `move()`/`setGeometry()` (lint: ok; read).
- Flatpak: `--socket=wayland` present, no `--socket=x11`.
- Window is a regular toplevel with the platform decoration; a layer-shell surface would be
  wrong here (the installer needs ordinary focus, IME, portals and pkexec dialogs). No
  `Super`/`Mod` shortcuts.
- Theming goes through one singleton: no hex outside `Theme.qml` except the QR code's
  `white`/`black` (`:3817,3829`), which must be literal for scan contrast.
- Gap scale: only 2/4/8/12/16/24 via tokens; grouped rows use outer 16 / inner 4 / gap 2
  (`DankListItem`, matches core-app-conventions); control heights 40/56, row 56, field 42
  (= `Theme.fieldHeight`); window radius/card radius 12 for a free card; dialog cards use
  centred `DankCard` (radius 12 is acceptable for a free card; the spec's 28 is for dialogs
  proper, see S-05).
- Pill buttons with pressed-corner 8 and press scale 0.98 match expressive style.
- Title weight Medium, secondary text 12 in `surfaceVariantText`, page title 28
  (`fontSizeXXLarge`), body 14 (`StyledText` sets the size explicitly, so the "unscaled
  default 14" trap does not bite).
- Every user string through `qsTr()` / `root.text()`; `installer/i18n_test.go` enforces it; Qt
  catalog loader exists because Quickshell loads none (README "Translation").
- Passphrase fields use `echoMode`, a reveal toggle and an error line; secrets never go to argv
  (backend contract).
- Branding resolver respected in all QML (no product literals found in `ui/`).
- Idle cost: no timers found beyond the install log; animations are one-shot `Behavior`s.

## Installer-specific tradeoffs (not violations)

- **T-01 Standalone Quickshell instance with local copies of the components.** A live
  installer cannot depend on Dux being installed or on DCommon's import path. Copying is
  right; the naming/numbers are N-09/N-10.
- **T-02 Dark only.** The installer runs before the user has a wallpaper or theme; documented.
- **T-03 Stock palette instead of `dms-colors.json`.** Same reason; revisit when the live
  image runs a Dux session with matugen (N-05).
- **T-04 Wide Flatpak permissions** for disk probing and host `pkexec`.
- **T-05 Product names in desktop/AppStream files.**
- **T-06 Quality floor stricter than core apps** (own hint bar, step dots, keyboard-first
  Enter-advance): kiosk wizard, not a settings app; the hint bar replaces `?`/F1 help.
- **T-07 Fixed first-run size 800x600** is a starting size; the min-size half is N-03/N-04.

## Spec bugs (feed back into dux-gui-spec)

**Lint false negatives**
1. `scripts/lint-app.sh` treats a Quickshell QML app as kind `app`. The QML-only checks
   (`font.pixelSize` literals, deprecated `Dank*` widgets, untranslated `text:` literals,
   `I18n`) run only for `shell-plugin`. Result here: `Dank*` ran clean, `font.pixelSize: 40/48`
   (`installer.qml:1844,3020`) was not flagged, nor `text: "..."`. Add a `qml-app` kind
   (any `*.qml` and no `plugin.json`) running those greps with `qsTr(` accepted as well as
   `I18n.tr`.
2. `qml_literals` only matches `spacing|radius|*margin|*padding|size|iconSize` single-property
   lines. `width: 96; height: 96; radius: 48` (several properties on one line), `implicitWidth:
   300`, bare `width:`/`height:` literals, `border.width: 2`, `Layout.maximumWidth: 300` are
   invisible. Either widen it (`(width|height|implicit(Width|Height)|Layout\.\w+)`) with a
   per-file allowlist for `Metrics.qml`, or state in the header that it checks only
   spacing/radius/padding.
3. Named literal colours (`color: "white"`, `"black"`, `"transparent"`) are not matched; the
   hex grep is the only colour check. This is also arguably right for the QR code; document the
   allowed exceptions (QR/barcode, `transparent`).
4. The desktop-entry check passes with no `StartupWMClass` for a Quickshell app, although
   `components/desktop-entry.md` says that is how the id is set. For a `*.qml` app whose desktop
   file lacks `StartupWMClass=`, warn.
5. No check for overlay behaviour (Escape, focus trap) or reduced-motion gating
   (`reduceMotion`) in QML apps; `Behavior`/`NumberAnimation` without a reduce-motion path is
   greppable.
6. `--device=all` and `--talk-name=org.freedesktop.Flatpak` in finish-args are not flagged
   (only `--filesystem=home|host`, x11).

**Lint false positives / noise**
7. The token file itself is flagged: `Theme.qml` hex lines are exactly where hex belongs
   (the Dux `Theme.qml`, `Style.qml` would be flagged equally). Exclude files that define
   `pragma Singleton` + `property color`, or `Theme.qml|Style.qml|Colors.qml`.
8. The hex check truncates to 8 hits, so a hit in the one file that matters
   (`DankButton.qml`) shared a list with 7 token definitions; sort non-token files first.
9. Output says "(not a layer-shell client)" for a Quickshell app: correct, but combined with
   "Layer-shell clients" heading it reads as a pass; for a toplevel app say "toplevel app:
   layer-shell not applicable".

**Spec inconsistencies / gaps**
10. `skills/qt-qml-app-on-niri/SKILL.md` checklist item 2 says `minimumWidth/Height about
    360x294`; `SKILL.md`, native-ness and core-app-conventions say 480 (360 stretch). Align.
11. `qt-qml-app-on-niri` offers only two routes: plain Qt and the Dux-files `FloatingWindow`
    (with DCommon). A **standalone Quickshell app with its own copy of the components, shipped
    as Flatpak** (this installer) is a third, real case; the spec should say whether to
    vendor DCommon, or copy tokens, and how to take an app-id (the StartupWMClass row is
    "read only", unverified).
12. No guidance for **kiosk / session-owning apps** (installers, first-boot wizards, greeters):
    toplevel vs layer-shell Overlay with keyboard Exclusive, window rule (`open-maximized`,
    `min-width`), reduced chrome. `layer-shell-surfaces` covers shell chrome only.
13. `tokens/design-tokens.md` gives `focusRingWidth 1.5` as a *user setting default*; the lint
    and checklist say "1.5 px at +3" as a rule. Apps outside the shell cannot read the setting:
    say what to use (this audit applied 1.5/3).
14. `Style.reduceMotion` / `Theme.reduceMotion` is "first class" but no spec file says how an
    app outside the shell obtains it (portal? `dms-settings`? env?). Installer uses an env var.
15. `dms-colors.json` fallback hex values (the "stock theme") are not listed in
    `tokens/color-roles.md`, so a standalone app cannot mirror them without reading
    `Theme.qml:49-56`. The installer's `#141218`-family values are Material baseline purple,
    which may or may not equal Dux's stock; unverified.
16. Dialog radius 28 vs free card 12: the spec has no row for an in-window modal card
    (centred confirm). This audit treated 12 as acceptable.
