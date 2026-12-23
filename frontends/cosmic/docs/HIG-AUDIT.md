# COSMIC frontend audit against cosmic-gui-spec

Audited 2026-12-14 at `origin/dev` (branch `audit/cosmic-2026-12`). Spec:
`cosmic-gui-spec` (router `SKILL.md`, `skills/cosmic-audit`,
`skills/cosmic-look-and-feel`, `reference/core-app-conventions.md`, `tokens/`,
`components/`). There is no official COSMIC HIG; the spec's rules are derived
from libcosmic and the core apps, so "violation" below means "departs from
what the core apps do". Severity follows `cosmic-audit`: critical = identity
or crash risk, major = departs from a library default or breaks a user
expectation, minor = polish.

Method: `scripts/lint-app.sh .` (64 warnings, 0 errors, triaged below),
`scripts/check-icons.sh` (5 names, 0 unknown), a read of `main.rs`/`ui.rs` and
`data/`, and `appstreamcli` / `desktop-file-validate`. Not run: any rendered
screenshot, Orca, a COSMIC session. Nothing here about accessibility behaviour
is tested.

Deliberate decisions that are NOT findings (AGENTS.md, DESIGN.md,
docs/DESIGN-AUDIT.md): the `tr()` i18n shim instead of `fl!` and
`i18n.toml` (`i18n.rs`); the wizard is a single `view()` with no nav bar or
context drawer; no cosmic-config (the installer persists nothing); no product
string in `src/`, branding through `branding.rs`; the `question()` page
replacing the page for confirmations is documented in DESIGN.md only as
"asks first", so it is listed below as a tradeoff, not hidden.

## Findings

Counts: 0 critical, 3 major, 7 minor, 3 packaging/policy notes.

### Major

| # | file:line | Issue | Spec | Fix sketch | Kind |
|---|---|---|---|---|---|
| M1 | `src/main.rs` (was the default `on_app_exit`) | The header bar's close button ended the process at once. DESIGN.md says Exit asks first and, mid-install, kills the wrapper's process group; the window X skipped both, so a root install could be left running. | `skills/keyboard-and-windows` ("Close handling: `on_close_requested` / `on_app_exit`") | `on_app_exit` returns `Some(Message::RequestQuit)`. **Fixed** (commit `cosmic: Esc closes...`, test `escape_closes_a_dialog_and_the_close_button_asks_first`). | violation |
| M2 | `src/ui.rs:1554`, `:1632`, `:1900`, `:2204` | The image, language/keyboard/timezone, wipe-or-free and disk pickers are `widget::mouse_area(row)` plus an empty-label `radio`. A `mouse_area` takes no focus, so Tab cannot reach a row and no key picks a disk or a language. Disk choice is the one irreversible decision, and it is mouse-only. | `skills/accessibility-status` "what you can do" item 1 (everything reachable by keyboard); `components/list-column.md` (`list::button(..).selected(bool)` is the selectable row) | Replace each `mouse_area(row)` with `widget::button::custom(row)` / `list::button(row).on_press(..).selected(i == sel)` and drop the empty radio. **Fixed in e37546a4** (`list::button` with a check on the chosen row; compiled and unit-tested, not rendered, so the look still needs a screenshot pass). | violation |
| M3 | `src/main.rs:86-97` | Window is 1000x700 default with a hard minimum of 880x560; the spec's default is no explicit size and a 360 px minimum with a condensed layout. The page bodies (fixed 260 px inputs, 20 px rail, 120 px header bar) are not condensed-safe. The comment in `main.rs` documents why (cosmic-comp opens at 2/3 of a small screen and pages were cut). | `skills/cosmic-look-and-feel` step 2 and checklist item 1; `tokens/sizing.md` | Keep the minimum; make the pages scroll or condense so 360 is reachable, then lower it. **Documented in 9de936c7** (DESIGN.md). Minimum kept: pages are not condensed, so it cannot drop to 360. | tradeoff |

### Minor

| # | file:line | Issue | Spec | Fix sketch | Kind |
|---|---|---|---|---|---|
| m1 | `src/ui.rs:2025-2067`, `src/main.rs` `view()` (`show_exit_dialog`...) | Exit, cancel and QR questions are hand-built full-page replacements (title, dividers, two buttons), not `Application::dialog()` / `widget::dialog()`. No icon, so a destructive question has no `dialog-warning` at 64 px. | `components/dialog.md`; look-and-feel step 7 | Return `widget::dialog().title().body().icon().primary_action(destructive).secondary_action(standard Cancel)` from `Application::dialog()`. Deferred: behaviour (page replaced vs overlay) changes. | tradeoff / violation |
| m2 | `src/ui.rs:1037` | `monotext(..).size(12)`. Lint did not catch it (see spec bugs). | look-and-feel step 6 (no `.size()`); `tokens/typography.md` | Drop `.size(12)`; monotext is the preset. **Fixed in c09aaa19** (not rendered; log density and the capture change). | violation |
| m3 | `src/ui.rs:2120`, `:2879` | `text::title1` on the welcome title and the install percentage; the house style uses `title2/3/4`. | look-and-feel step 6 | `title2` for the welcome heading; the big percentage is a deliberate hero number. Deferred: design judgement. | tradeoff |
| m4 | `src/ui.rs:1023`, `:1406` | Literal radii: `4.0` for the rail dot, `48.0` for the 96 px welcome disc. | `tokens/radii.md` | Use `cosmic.corner_radii.radius_xs` / `radius_xl`. A circle is the intent, and the theme's roundness setting would square it, so deferred. Lint hit is a true positive but low value. | violation (cosmetic) |
| m5 | `src/ui.rs:1403` | `Color::from_rgba(accent...., 0.18)`: the accent from the theme with a literal alpha. Colour source is the theme. | `tokens/color.md` | None needed; note only. | false positive (partial) |
| m6 | `src/main.rs:2149-2160` | Header carries a step caption, a fixed 120 px progress bar and a text `Exit` button. Core apps put icon buttons / menu in the header. A standard text button is allowed, but with the rail under the header the step is shown twice. | `components/header-bar.md`; `core-app-conventions.md` (header slots) | Keep Exit; consider dropping either the caption or the rail. Deferred: design judgement. | design judgement |
| m7 | `src/ui.rs:1293` (`view`) | No content `max_width`: at 1000 px the forms span the window. The template uses 600, Settings 800. | `core-app-conventions.md` ("Settings page width") | `.max_width(800)` and centre the column in `view()`. Deferred: visual change that needs a render to judge. | violation |

### Packaging and policy

| # | file:line | Issue | Rule | Fix | Kind |
|---|---|---|---|---|---|
| p1 | `data/org.tunaos.InstallerCosmic.metainfo.xml` | Lacked `<provides><id>com.system76.CosmicApplication</id>` and claimed `display_length >= 360` while the window minimum is 880x560. | `skills/desktop-entry-metainfo` (required-by-template facts) | **Fixed**: provides added (`appstreamcli validate` still passes), `display_length` 600. | violation |
| p2 | `data/*.desktop:3-4,9`, `data/*.metainfo.xml` `<name>`, `<summary>`, `<description>`, `<developer>`, `<url>` | Product strings ("Install TunaOS", "tunaos", "TunaOS COSMIC live image"). Repo CLAUDE.md forbids a hardcoded product in a frontend and says to go through the branding resolver. The KDE frontend carries the same desktop file. | root CLAUDE.md "Don't hardcode a product" | A static .desktop cannot call the resolver. Generate the three files at image build time from `branding.json`, or name the app "Installer" with the product in an override. Design call for the owner, so left. | policy violation |
| p3 | `data/*.metainfo.xml` screenshots, `<url>`s | All URLs point at `tuna-os/tuna-installer-cosmic` `main`, the pre-monorepo repo; the images are now `frontends/cosmic/docs/screenshots` in `bootc-installer`. Also `Categories=System;` has no `COSMIC` (template has it); `Exec` has no `%F`/`StartupNotify`. | `skills/desktop-entry-metainfo` | Re-point URLs; add `StartupNotify=true`. `COSMIC` category is optional ("[derived]"). Left: URL policy is the owner's. | stale data |

## Checked and fine

- Identity: `APP_ID` (`main.rs:63`) = `.desktop` stem = metainfo `<id>` = icon name = Flatpak `app-id` = `Application::APP_ID`; reverse-domain, not the template placeholder; `desktop-file-validate` clean.
- Spacing: every `.spacing()`/`.padding()` uses `theme::active().cosmic().spacing` tokens (lint `hardcoded-spacing`: ok). Layout is `settings::section` + `view_column`.
- Text presets: `title2` page titles, `body`, `caption`, `caption_heading` for the rail; no `.size()` on any non-mono text.
- Colour: status colours come from `warning_text_color`, `destructive_text_color`, `success_text_color`, `accent_color`, `on_bg_color`. The comment at `ui.rs:2713` explains why `widget::warning` is not used and the replacement keeps theme colours. No hex literal in the UI.
- Buttons: primary `suggested`, the erase action `destructive`, Back/Cancel `standard`; Cancel is always present on questions; disabled state is an `on_press`-less button (`nav_row_live`).
- Icons: 5 names, all in the COSMIC catalogue (`check-icons.sh`); 16 px in controls, 64 px for hero.
- Strings: all through `tr()`; `no_widget_takes_a_bare_string` enforces it.
- Password fields use `secure_input` with a visibility toggle; confirm field mismatch is shown as text, not colour alone.
- Esc is now handled (see M1 fix); Tab/Shift+Tab are the framework's. No Super binding.
- Window: `size_limits` set; no `exit_on_close(false)` needed (single-window installer).
- App deprecations: no `cosmic::app::context_drawer` use.
- `a11y` feature on (template default). Spec status: experimental; `text_input` has no AccessKit node of its own (`libcosmic#1429`); `src/a11y.rs` supplies the nodes that libcosmic does not: `Field` for the text and password fields, `Control` for `dropdown`, `radio`, `toggler` and the linear progress bar. `PickList` gives a name and a state to the rows of a list, and `Check` makes a `checkbox` work with the keyboard and a screen reader. A screen reader can read the `Control` widgets but not operate them, no key operates `dropdown`, `radio` or `toggler`, and the show/hide button in a password field is not in the tree (#675 tracks what is still open; see `DESIGN.md`). The patched shell (`patches/iced_winit`) routes a Click request to its target, also for a list row. Not tested with Orca.
- Capture mode refuses `StartInstall`; the screenshot harness is safe to run.

## Lint false positives (spec bugs)

For `cosmic-gui-spec`; each is why a clean app still gets a warning.

| Rule | Hits here | Why it is wrong | Suggested change |
|---|---|---|---|
| `missing-i18n` | 43 warnings | Fires on test code (`#[cfg(test)]` modules), `assert_eq!`/fixture text, and doc comments' quoted strings (`image_catalog.rs:250-256`, `plan.rs:817`, `recipe_compliance.rs:149-151`, `ui.rs:3092-3097`, capture.rs). Cannot tell a widget call from a test literal. | Skip lines inside `mod tests`, `assert`, and files named `*_tests.rs`/`capture.rs`; accept `lint-ignore` file-level. |
| `missing-i18n` (no `i18n.toml`) | 1 | Assumes `fl!`/i18n-embed. This app has a documented own `tr()` catalogue (`i18n.rs`, `i18n/*.json`). | Recognise an `i18n/` dir with catalogues, or let `Cargo.toml` metadata opt out. |
| `config-storage` | 1 | "No cosmic-config usage" is reported for an app that has no settings or state to store. | Only warn if the code writes a file under `XDG_CONFIG_HOME` / `dirs::config_dir`. |
| `hardcoded-size` | 15 | `Length::Fixed` on a 1 px rule, an 8 px dot, a 96 px icon box and 260 px control columns is the library's own idiom (store, settings use the same); the rule text says "unless a canvas needs it" but cannot see one. | Exempt `Fixed` on `space::horizontal()/vertical()` and on `icon`/image containers; downgrade to INFO. |
| `hardcoded-color` | 1 (`ui.rs:1403`) | The RGB comes from `cosmic.accent_color()`; only the alpha is a literal. | Do not flag `Color::from_rgba` when the first three args are not literals. |
| `hardcoded-radius` | 2 | A circle (`radius = side / 2`) cannot be expressed by a theme radius; would square off under Round -> Square. | Allow a radius commented `// circle`. |
| `hardcoded-text-size` | 0, but `ui.rs:1037` missed | The regex needs `text|title|heading|body|caption` before `.size(`; `monotext(..).size(12)` slips through, as does a call split across lines. | Add `monotext`, and match across a line break. |
| `metainfo` | 1, before p1 was fixed | Correct hit. But the rule demands `<provides><id>` while `appstreamcli` rejects `<binaries>` wrapping the template shows (`unknown-provides-item-type binaries`); the template block in `skills/desktop-entry-metainfo` says `(+ <binaries>)`. | Document `<provides><id>..</id><binary>..</binary></provides>`. |
| Router | n/a | `SKILL.md` and `skills/cosmic-audit` name `COSMIC-AUDIT.md` as the report, and the audit router names no HIG-audit skill; the task text says `skills/hig-audit`, which does not exist (the dir is `skills/cosmic-audit`). | Align the names. |
| `scripts/lint-app.sh --cargo` | n/a | `${PIPESTATUS[0]}` is read after an `if ! cargo ... \| tail` compound, so it probably does not hold clippy's status (not run here; `--cargo` skipped). | Capture the status before the `if`. |

## What was fixed

Round 2: M2 (e37546a4), M3 documented (9de936c7), m2 (c09aaa19). m1, m3, m4, m6, m7 deferred (reasons in the table); p2 and p3 belong to the cross-frontend product-string pass.

1. `cosmic: Esc closes an open dialog; the header close button asks first` (M1, plus Esc per keyboard rules).
2. `cosmic: metainfo provides the COSMIC application id; display_length matches the window minimum` (p1).

## Verification

- `python3 shared/ci/frontend_tests.py cosmic`: 236 passed (before the fix), 1 ignored. After the fix the new test passes alone (`cargo test --locked escape_closes`) and `cargo check --locked` is clean. `cargo check --offline` fails here (crates not cached); the online check passed.
- `cargo clippy --all-features -- -W clippy::pedantic`: not run (pedantic over a 18k-line crate is a separate cleanup, not part of this audit).
- `appstreamcli validate --no-net` and `desktop-file-validate`: pass (pedantic notes only, same as before).
- Not verified: rendered appearance of any page, keyboard-only operation, Orca.
