# The wizard of the frontends on Rune

`bootc-wizard` is everything of an installer but the drawing. It knows no toolkit. A frontend
on Rune draws what `Wizard::screen()` says with the widgets of its desktop, and tells the
wizard what the user did. It has no words and no logic of its own;
`tests/unit/test_rune_frontends.py` holds it to that.

| Module | What |
|---|---|
| `screen` | The pages as data: a `Screen` has an icon, a title, a line, `Block`s and `Action`s |
| `words` | Every word, in English, with the translations of all frontends (`po/`) |
| `icon` | What an icon means, its names in the icon theme of a desktop, and a built-in one |
| `wizard`, `pages` | Which pages show, the choices, what is missing, and each page |
| `disks`, `vardisk`, `region`, `check`, `gate`, `eula`, `credits` | The choices and rules of single pages |
| `access` | The screen reader and the size of the display, on the first page of a live session |
| `install`, `recipe` | The run through fishermand: Install, Cancel, the recovery key, Handoff |
| `legacy`, `run` | The deprecated `fisherman` command: `TUNA_INSTALLER_BACKEND=legacy`, or no socket |
| `autoinstall`, `companion` | A recipe from the command line; the form on a phone |
| `preview` | Every page, filled for a picture: `--page NAME`, `--list-pages` |
| `xsettings` | Xfce's `xsettings.xml`: the dark theme, and the window scaling on X11 |
| `drive` | Goes through it by itself, with the feature `e2e` |

## This computer's system instead of a download

The question before the install offers to copy the system that the computer runs
(`shared/probe/README.md`, "Install from the bootc storage of this computer"). The choice
exists only with the `fisherman` command (`legacy`): fishermand's `Install` takes no source,
and its probe does not report the storage of bootc, so with the daemon nothing is offered.

## A frontend

There is a `<name>-rune/` for each of the six desktops; `main.rs` hardly differs between them.
Its `Desktop` says what the desktop has of its own: the app id, the command that sets the
keyboard, the tool that opens its network settings, whether the phone form is offered, and how the
screen reader and the size of the display are changed (`access`), where that is known.

```rust
let start = Start::from_args(DESKTOP);       // the id, the folder and the settings of this desktop
Application::new(DESKTOP.id(), start.title()).run(|handle| {
    let remote = move |job| handle.update(|app, ev| ask(app, ev, job));
    Installer(start.open(Arc::new(remote)))
});
```

- `view` draws `wizard.screen()`, with `wizard.dialog()` over it when there is one.
- A widget calls `press(id)` for an action, `pick(list, id)` for a row, `write(field, text)`
  and `toggle(id, on)`. Escape is `escape()` and Enter is `enter()`: that one never starts an
  install. Ask `may_close()` before the window goes.
- After each of them it does what `effects()` returns: move the focus, scroll, copy, close.
- Icons: hand `Icon::built_in()` to the kit once, then draw `icon.name(suffix, has)`: the
  first name that the theme of the desktop has, or the built-in icon.

## Text

Each page has an icon, a title of up to 30 characters and one sentence of up to 90. A row has
a title and at most one detail of up to 60. What only an expert needs (serials, the image, the
log) goes in `Block::Details`, which is closed. A test holds every page to this in English.

A new string goes in `words.rs`. Then write the template anew:

```bash
UPDATE=1 cargo test
```

The template also has every literal that another file of `src` or of `shared/rust/src` gives to
`tr` or `tr_with`, and the `step_*`, `validate_*`, `confirm_plan_*` and `filesystem_*` lines of
`shared/branding/copy-defaults.json`. Show such a line with `words::line`, a problem of the
backend with `words::problem` and the step of the install with `words::step`: they translate our
line and keep a product's own. Each message also needs its German entry in `po/de.po`; a test
fails without it.

The install log, a backend message with no `validate_*` line, and names that come from the system
or the image catalog are not translated.

The limits of 30, 90 and 60 characters hold for English only. A translation may be longer, but
its text must wrap and never be cut.

`branding.json` replaces the lines that have a `copy` key (`shared/branding/README.md`).
The progress page shows its `slides`, or else the `carousel` of the image
that is installed ("Progress slides" there).

## Tests

```bash
FISHERMAND_BIN=/path/to/fishermand cargo test --all-features
```

With `FISHERMAND_BIN` it also walks against `fishermand --mock`: an install, with and without a
TPM, one that fails, one that is cancelled, a disk in use, and moving the running system.
Without it these walks are skipped. CI builds `fishermand` from the `fisherman` submodule and
sets `FISHERMAND_REQUIRED=1`, which makes a walk that would be skipped fail. A failed move of the
running system is not a scenario of the pinned daemon, so a fake in `tests.rs` answers that
install.

The `tests.rs` of each frontend also has one walk from the first page to the last with the
keyboard alone (`testing/keyboard_walk.rs`): Tab, Shift+Tab, the arrows, Space, Enter and
Escape, against the `no-tpm` mock, under the same rule. It asks Rune which control has the
focus, so an unreachable one fails with its key. It does not cover whether the focus is visible
or its order makes sense (a person does that), or the pages and controls off that way.

To picture the pages of a frontend, check that none is blank and that Japanese has a font, and read
what a screen reader gets:

```bash
shared/wizard/scripts/capture.sh BINARY DIR
```

```bash
shared/wizard/scripts/audit.py BINARY DIR
```

The same pages in a small window, at scale 2, dark and in high contrast, next to those of
`capture.sh`:

```bash
shared/wizard/scripts/variants.sh BINARY DIR OUT
```

```bash
xvfb-run -a dbus-run-session -- shared/wizard/scripts/screen-reader.py BINARY
```

To type Japanese into the name fields with Fcitx 5 and Anthy, over XIM, and keep pictures of the
composition and the candidates in `OUT`:

```bash
xvfb-run -a dbus-run-session -- shared/wizard/scripts/input-method.py BINARY OUT
```

`--snap`, which `capture.sh` uses, is only in a debug build. A release build, as in a Flatpak,
is pictured from its windows, on an X server with nothing else on it:

```bash
xvfb-run -a -s "-screen 0 1400x1000x24 -noreset" shared/wizard/scripts/window-pictures.py BINARY DIR
```
