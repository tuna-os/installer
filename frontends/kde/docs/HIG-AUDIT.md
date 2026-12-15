# KDE frontend: HIG audit against kde-gui-spec

Audited 2026-12-14 on branch `audit/kde-2026-12` (from `origin/dev`), tree
`frontends/kde/`. Spec: `kde-gui-spec` (`SKILL.md`, `skills/kde-hig-audit`,
`skills/kde-look-and-feel`, `reference/core-app-conventions.md`,
`tokens/breeze-metrics.md`, `tokens/typography.md`, `skills/about-and-metadata`).
Method: `scripts/lint-app.sh frontends/kde`, a full read of all 23 QML files,
`main.cpp`, `data/`, then the 12 categories of `kde-hig-audit`.

Not run: a build, `ctest`, the capture harness and `qmllint` (Qt6 development
packages and `qmllint` are not installed on the audit host). Everything below
is from static reading, so runtime claims (focus order, rendering) say so.

Read first and respected: `AGENTS.md`, `DESIGN.md`, `docs/DESIGN-AUDIT.md`,
`docs/PARITY.md`. Items marked **[tradeoff]** are consequences of a documented
installer decision; items marked **[violation]** are plain deviations from the
spec or from the installer's own documented rules.

Severity: critical (broken or inaccessible), major (clear HIG violation),
minor (polish). No critical findings.

## Fixed in this branch

| Commit | Category | Change |
|---|---|---|
| `fix(hig): units` | 3 Units, typography | `modules/progress/contents/ui/main.qml`: the hand-drawn progress bar used `implicitWidth: 200`, `implicitHeight: 6` (twice); now `Kirigami.Units.gridUnit * 11` and `Kirigami.Units.mediumSpacing`. The log used `font.family: "monospace"`; now `Kirigami.Theme.fixedWidthFont.family` (as `recoverykey` already does). |
| `fix(hig): controls` | 6 Controls | `modules/disk/contents/ui/main.qml`: the image-catalog search was a bare `TextField`; now `Kirigami.SearchField`, the spec's search control and what `PickerList.qml` already uses. `objectName` and `id` kept. |

No string, copy key or `.ts` template changed, so no catalog regeneration.

## Findings

### Major

**M1. Back and Next are bare buttons in the page body, no default action** [violation] **Fixed `bed1cf4b`** (footer, one `DialogButtonBox` per button, roles, padding overrides gone; no Enter default, see M2; not built or rendered)
`src/qml/Wizard.qml:434-458` (Back), `:460-521` (Next). Spec: `core-app-conventions.md`
(dialog and page action placement), `skills/navigation-patterns`: wizard actions
belong in a footer `QQC2.DialogButtonBox` / `Kirigami.Page.actions` so spacing,
focus order and the default (Enter) action come from the style. Here the pair
sits in a hand `RowLayout` with per-button `topPadding`/`leftPadding` overrides,
and `highlighted` is the only "primary" cue. Fix sketch: move the row into
`Kirigami.Page.footer` with a `DialogButtonBox`, buttons with
`DialogButtonBox.buttonRole`, keep the objectNames (`backButton`, `nextButton`,
which `walk.cpp` and `capture.cpp` use). Needs a capture re-baseline, so not
done here.

**M2. No keyboard or focus management anywhere** [violation of DESIGN.md "Preserve a complete keyboard navigation order"; unverified at runtime] **Fixed `ad1b7ab0`** (first control focused after each step; Alt+Left and Alt+Right; Enter deliberately not bound; not run)
`grep` finds no `Keys.*`, `Shortcut`, `focus:`, `forceActiveFocus` or
`KeyNavigation` in `src/qml` or `modules`. Consequences to check on a running
build: after a slide, focus is wherever it was (the hidden previous page's
control can keep it); Enter does not advance (a consequence of M1); the picker
steps give the list `activeFocusOnTab` but no initial focus on the search field.
Spec: `skills/accessibility`. Fix sketch: on `currentIndexChanged`, focus the
step's first control (search field on the three pickers, first field on
account/encryption) and rely on a default `DialogButtonBox` button for Enter.
Never bind Enter on the confirm step to Install (DESIGN.md).

**M3. Capitalization of buttons and headings is inconsistent** [violation] **Partly fixed** (see the commit `fix(kde): title case`): "Keep Installing", "Stop the Installation" (button and title), "Exit Installer?", "Look for Disks Again", "Copy Install Log", templates and `capture.cpp` updated. **Deferred**: every other string named here is in the shared screen contract (`shared/flow/screens.yaml` names "Not now", "Try again", "Power off", "Network settings", "Terms of use", "Existing data found"), which is sentence case and common to all frontends; changing KDE alone breaks parity, and `shared/` is out of scope. Needs a contract decision.
Spec `tokens/typography.md`: buttons, menu items, headings and window/dialog
titles are title case; labels before controls, sentences, tooltips and
placeholders are sentence case. The frontend mixes both:
- Sentence-case buttons: "Keep installing" (`src/qml/Main.qml:39`,
  `modules/progress/contents/ui/main.qml:82`), "Try again"
  (`modules/done/contents/ui/main.qml:278`, `modules/recoverykey/contents/ui/main.qml:105`),
  "Not now" (`handoff:169`), "Install now" (`tryorinstall:104`), "Look for disks
  again" (`disk:245`), "Copy install log" (`done:309`), "Network settings"
  (`network:81`, `src/qml/NetworkGate.qml:48`), "Power off"
  (`requirements:80`, `rst:72`, `eula:61`, `disk:255`).
- Title-case buttons in the same app: "Install to Free Space" (`wipefree:92`),
  "Erase and Install", "Show QR Code for Recovery Key" (`recoverykey:162`).
- Sentence-case headings and dialog titles: "Existing data found"
  (`wipefree:41`), "Intel RST is on" (`rst:34`), "Terms of use" (`eula:34`, while
  the step name in `Wizard.qml:87` is "Terms of Use"), "No internet connection"
  (`network:53`), "Exit installer?" (`Main.qml:28`), "Stop the installation?".
Fix sketch: pick the spec rule, change the `qsTr` source strings, then run
`python3 shared/i18n/templates.py kde` and `catalogs.py fr kde`. Not done: it
touches the `.ts` templates and the French catalog, and the shared screen
contract (`shared/flow/screens.yaml`, `parity_report.h`) matches screens by
keywords that must be re-checked, and no build was available to run
`test_backend` against it.

**M4. Static metadata names a product, against the branding-resolver rule** [violation; partly tradeoff]
`data/org.tunaos.InstallerKde.desktop:3-4,8` ("Install TunaOS", "Install TunaOS on
this computer", keyword `tunaos`) and `data/org.tunaos.InstallerKde.metainfo.xml:2,8-9,13-24,36-37,62,64-65,69-72`
(name, summary, a description that says "TunaOS" five times, developer, URLs,
keyword). AGENTS.md: "Nothing in this tree names a product", and the repo
CLAUDE.md forbids hardcoded product strings. The application id
`org.tunaos.InstallerKde` is a technical identity and is fine. The launcher name
is the part the user sees in a menu on a product that is not TunaOS. Tradeoff:
a `.desktop` and a metainfo are read by tools with no access to the resolver;
the fix needs a design choice (neutral "Install Linux" text, or a build step
that fills the name from `shared/branding`). Left as a finding.

**M5. Metainfo screenshot and project URLs are dead** [violation]
`data/org.tunaos.InstallerKde.metainfo.xml:27-46` points at
`raw.githubusercontent.com/tuna-os/tuna-installer-kde/main/docs/screenshots/{01-welcome,02-disk,03-encryption,05-progress}.png`.
The repo is the monorepo now and the files are `01-tryorinstall.png`,
`09-disk.png`, `11-encryption.png`, `14-install.png`; the comment above them also
names a workflow that no longer exists (`screenshots.yml`). `<url>` entries
(`:69-71`) still name the old repository. A software centre or
`appstreamcli compose` shows no screenshots. Fix sketch: monorepo raw URLs under
`frontends/kde/docs/screenshots/` on the branch that is public (`prod`), new file
names. Needs the owner's pick of branch and URL, so not done.

### Minor

- **m1. Dimming by `opacity: 0.75`/`0.8`** [violation of `tokens/colors.md`; spec `core-app-conventions.md` marks raw opacity "L, do not copy blindly"]. Nine sites: `tryorinstall:74`, `network:69`, `rst:62`, `wipefree:70`, `handoff:105`, `confirm:416`, `done:138,202,302`. Use `Kirigami.Theme.disabledTextColor` (already used in `Wizard.qml:330`, `progress`), which tracks the scheme. Not changed: the colour is lower contrast than 0.75 text on some schemes, a visual call.
- **m2. Step heading is a `Label` with a hand-sized font** [violation]. `src/qml/Wizard.qml:372-375` (`font.pointSize: ... * 1.6`). Spec: `Kirigami.Heading`. Fix: `Kirigami.Heading { level: 1 }`; changes the rendered size, so a capture re-baseline.
- **m3. Exit dialog hand-builds its footer** [violation]. `src/qml/Main.qml:26-51`: a `Kirigami.Dialog` whose footer is a `RowLayout` of plain `Button`s, neither marked default nor destructive. `modules/progress/contents/ui/main.qml:59` already shows the right shape (`Kirigami.PromptDialog` with `customFooterActions`). Fix: same pattern, "Keep Installing" as the default.
- **m4. The install log has no accessible name** [violation, a11y]. `modules/progress/contents/ui/main.qml` `TextArea` (id `logView`, about `:203`). Add `Accessible.name`. Needs a new string, so a catalog update.
- **m5. Metainfo claims more than the window does** [violation]. `metainfo.xml:60-61` says `display_length >= 360` and `supports touch`; `Main.qml:57` sets `minimumWidth: gridUnit * 34` (about 612 px) and the layout has no narrow mode (`skills/convergence`). Drop the claim or add a narrow layout. Installer decision.
- **m6. Desktop entry thinner than the spec** [violation]. `.desktop` lacks `Qt;KDE;` categories, `StartupNotify=true`, `GenericName` (`skills/about-and-metadata`). `appstreamcli validate --pedantic` reports `releases-info-missing` and `cid-contains-uppercase-letter` (the id is fixed by M4's note, so the second is [tradeoff]). `desktop-file-validate` is clean.
- **m7. Jargon "Handoff"** as a step name and in copy (`Wizard.qml:96`, `handoff` "The handoff did not start"). The id is fixed by `shared/flow/screens.yaml`; the visible name and error text can be plain ("Restart", "The switch did not start"). Catalog change.
- **m8. Disk fallback hard-codes a size** [violation of AGENTS.md "Do not add a ... size formatter"]. `modules/disk/contents/ui/main.qml:235` falls back to "at least 50 GiB" when the probe gives no `minimalDiskSize`. Show the sentence without a number instead.
- **m9. Label too long** for a button: "Show QR Code for Recovery Key" (`recoverykey:162`); spec: no longer than "Configure Keyboard Shortcuts" (29 characters; this is 29, borderline). Shorten to "Show QR Code" with `Accessible.name` as the full text.
- **m10. Plain `CheckBox` among FormCard delegates** [nit]. `modules/eula/contents/ui/main.qml:110`; every other checkbox row is a `FormCheckDelegate`.
- **m11. Destructive styling is inconsistent** [tradeoff]. Confirm's Install turns negative-coloured (`Wizard.qml:500-507`); the earlier "Erase and Install" buttons (`wipefree:99,111,129`) do not. Plausibly deliberate (the confirm step is the boundary, DESIGN.md), noted for a design decision.
- **m12. The hand-drawn progress bar paints nothing while indeterminate** [tradeoff, documented]. `modules/progress/contents/ui/main.qml:~141-160`: the comment explains why the style delegates were replaced (measured, offscreen). The `contentItem` draws `visualPosition * width`, which is 0 when `indeterminate`, so the first moments show an empty groove; the `BusyIndicator` covers that. Revisit when someone confirms the native delegate paints on a real Breeze desktop, as the comment says.
- **m13. `Next` colouring and arrow side are done by hacks** [tradeoff]. `Wizard.qml:473` (`LayoutMirroring.enabled`), `:505-507` (`Theme.inherit`, `Theme.textColor`, `icon.color: "transparent"`). Works; fragile across Kirigami releases. Folds into M1.
- **m14. Text concatenation of copy** [tradeoff]. `modules/progress/contents/ui/main.qml:41` joins `text("progress_title") + " " + disk + ". " + text("progress_note")`; sentences assembled from parts do not translate well (`skills/i18n`). Branding copy stays in one language (#311), so a copy key with a `%1` would be the fix.

## Installer-specific tradeoffs (documented, not defects)

- `Kirigami.AbstractApplicationWindow` + `Kirigami.Page` host instead of `ApplicationWindow`, no drawer, no menu bar, no About page (DESIGN.md: a wizard; KISS shape). No window-geometry memory: a one-shot installer.
- Slide transitions without a `SwipeView` (KISS's reason), and a step indicator in the page body (DESIGN-AUDIT "No step indicator, fixed").
- `qsTr()`/`tr()` and Qt `.ts`/`.qm` catalogs instead of `i18n()`/KLocalizedString: nothing links KF6, Kirigami and Addons are runtime QML imports only (AGENTS.md "Strings", `progress` comment on `KLocalizedContext`).
- Every product word (welcome, confirm, progress, done lines, Install button) comes from `InstallerController.text(...)` / `productName`, not literals (checked; see below).
- The warning on the disk step and the confirm step carry fixed wording for the shared screen contract (comments in `disk` and `confirm`).
- Black-on-white QR plate (`modules/recoverykey/contents/ui/main.qml:265,290`): a scanner needs it regardless of scheme.
- `org.kde.desktop` forced as default style with an environment override (`main.cpp`), no `KIconTheme::initTheme`/`KAboutData` because no KF6 link.
- Back hidden on install, recovery-key, handoff and done; Next hidden on pages that carry their own buttons.

## Checked and fine

- No raw `Text`; `Label`, `Kirigami.Heading` and `SelectableLabel` throughout (lint clean).
- Style `org.kde.desktop`, no Material or Basic or Fusion; unversioned `org.kde.kirigami as Kirigami`; no KF5 leftovers (lint clean).
- Pixels and durations: after the fix every size is `Kirigami.Units.*` or `cardWidth` derived from it (`Wizard.qml:572`); slide durations use `Units.longDuration`, which becomes zero when the user disables animations, so reduced motion is honoured.
- Colours: all from `Kirigami.Theme`; dark mode and accent follow the scheme. Only the QR plate is fixed (above).
- Ellipsis is U+2026 everywhere; no `...` in user text (lint clean); placeholders carry none.
- No checkable `Button`, no Meta shortcuts, no bare function keys (lint clean).
- All 31 icon names resolve in Breeze (lint icon check); symbolic suffix used at small sizes, full-colour names at huge and enormous sizes.
- Feedback uses `InlineMessage` with actions (retry, network settings), never a "done" toast; errors name a next step; destructive stop on the progress page asks first (`PromptDialog`), and a close during an install asks first (`Main.qml:19`). Escape and page activation never start or confirm a destructive action (`Wizard.qml:243-253` documents it).
- Password fields get an accessible name that is not their text (`NamedPasswordField.qml`); the recovery key's accessible name is intentional (shared flow rule).
- Pickers: `Kirigami.SearchField` over a framed list with a check mark, empty state through `PlaceholderMessage` (`PickerList.qml`).
- No "Advanced" page, no settings storage, no restart-required settings; no `.kcfg` is expected for a one-shot wizard.
- `desktop-file-validate` passes; `appstreamcli validate --pedantic` has two pedantic notes only (m6).
- Secrets: nothing in QML logs the passphrase, password or recovery key.
- `python3 -m pytest tests/unit/test_ci_frontend_meta.py`: 57 passed.

## False positives and gaps in `lint-app.sh` (feed back into kde-gui-spec)

1. **Qt-translation lane is reported as untranslated.** "Untranslated or Qt-translated strings (QML)" flags 206 `qsTr(...)` lines and "Qt tr() in C++" flags 34 lines. For an app that deliberately links no KF6 and ships `.ts`/`.qm` catalogs (AGENTS.md), these are correct, translated strings. The spec should name a "no-KI18n lane" (qsTr plus catalog) or let a project declare it, instead of failing every string. Also the first rule fires on `ListElement { name: qsTr(...) }`, which is a model row, not a missing wrapper.
2. **`main()` check fails apps with no KDE Frameworks link.** "missing `KLocalizedString::setApplicationDomain` / `KAboutData`" and the `KIconTheme::initTheme` info line are right for KF apps and wrong here; the same gate as (1) applies.
3. **Hard-coded colours: no allow-list.** `modules/recoverykey/contents/ui/main.qml:265` (`"white"`) is a QR code plate, which must not follow the scheme. A `// kde-lint: allow-color <reason>` marker would keep the rule strict without false positives.
4. **False negative: `implicit*` sizes.** `implicitWidth: 200`, `implicitHeight: 6` (now fixed) passed the "Hard-coded pixel metrics" check, which matches `width|height|margin|spacing|radius` and not `implicitWidth/Height`, `Layout.preferred*`, `Layout.minimum*`.
5. **False negative: font and dim hacks.** `font.family: "monospace"` (now fixed), `font.pointSize: ... * 1.6` standing in for a Heading, and `opacity: 0.75` text dimming (nine sites) are not caught; all three are spec rules (`tokens/typography.md`, `tokens/colors.md`).
6. **Capitalization and metadata are unchecked.** No check for title-case buttons, for desktop-file categories (`Qt;KDE;`, `StartupNotify`) or for metainfo screenshot URLs (a plain HTTP HEAD in `--net` mode would have caught M5).
7. **Spec path drift.** The task and `SKILL.md` refer to `skills/hig-audit`; the real directory is `skills/kde-hig-audit` (the lint's closing hint is correct).
8. **Truncation hides which rule fired.** The lint prints the first 10 hits and "... N more"; for the qsTr rule that hides every real miss behind 206 lines. Group by file or exclude `qsTr` when the lane is declared (see 1).
