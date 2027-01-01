# Checks of the Rune installers in a real desktop (#780)

What the other automatic checks can't show about the six
[Rune frontends](../../shared/wizard/README.md). The issue is
[#780](https://github.com/tuna-os/installer/issues/780).

The maintainer decided on 2027-01-01 who does them:

- **CI does them on all six desktops**, in a [machine](../../tests/rune-vm/README.md)
  with the real desktop, Orca and a Japanese input method.
- **A person does one [short try](rune-manual-checks-vm.md) on GNOME**, of about
  15 minutes, before the live ISOs and the Flatpaks switch (#802 to #807): hear Orca
  once, and scan the code with a real phone.

This page is the full list, and how to try any of it by hand, also without the machine.

> [!WARNING]
> **A full run of an installer can erase a disk.** A run without `--page` uses
> this computer's fishermand, or else the `fisherman` command. On a computer
> that matters, stop before **Install**, or use a throwaway VM. On live media, a
> row picked on the language, keyboard or time zone page also changes the
> session at once. Better, use one of the two runs against a mock below.

## Results

| Line | Who | Desktops |
|---|---|---|
| 1. Real session | CI opens it, sets the scale and the colors and takes pictures. Someone looks at them | All six |
| 2. Orca | CI compares what Orca says with what is on the page. A person hears it once | All six, the person on GNOME |
| 3. Keyboard only | CI | All six |
| 4. Input method | CI | All six |
| 5. Phone | CI sends the form from a browser with the size of a phone. A person scans the code once | GNOME. No other frontend offers the phone yet |
| 6. Accessibility button | CI | COSMIC and XFCE. The others don't have the button |

What CI found is in the last run of
[`rune-vm.yml`](https://github.com/tuna-os/installer/actions/workflows/rune-vm.yml?query=branch%3Adev):
each check is a line in the log, and the pictures are its artifacts.

The short try by a person. **CI, an agent or a script never ticks these:**

- [ ] Orca can be heard and followed on GNOME
- [ ] A real phone scans the code and sends the form on GNOME

## How to run

Note the commit you test (`git rev-parse --short HEAD`). Run these in the
`<name>-rune/` folder of the desktop you are logged in to.

**One page.** It has made-up data and installs nothing:

```bash
cargo run -- --list-pages
cargo run -- --page disk
```

A page opened this way is enough to look at it and to hear it. It isn't a full
run: the focus isn't placed as on arrival, nothing asks the backend, the erase
countdown is skipped, and the phone dialog has an example code with no server.

**A full run against a mock.** `fishermand --mock` is a made-up backend that
writes to no disk. Build it once, from the root of a clone with submodules:

```bash
git submodule update --init --recursive
(cd fisherman/fisherman && go build -o /tmp/fishermand ./cmd/fishermand)
```

Pick one of the two runs below. Leave its mock running in a terminal of its own,
and stop it before you start another. In a second terminal, the frontend is
pointed at the mock. `--backend daemon` keeps it from falling back to the
`fisherman` command.

- **Rehearsal**, for lines 1 to 4. `BOOTC_DEMO=1` plays the install and changes
  nothing. It also skips the backend's checks of what you type and serves no
  phone form.

  ```bash
  mkdir -p /tmp/rune-mock
  /tmp/fishermand --mock --scenario happy --socket-dir /tmp/rune-mock
  ```

  ```bash
  env -u TUNA_FISHERMAN_SOCKET -u TUNA_FISHERMAND_SOCKET \
      FISHERMAND_SOCKET_DIR=/tmp/rune-mock BOOTC_DEMO=1 cargo run -- --backend daemon
  ```

  `/tmp/fishermand --list-scenarios` names other scenarios than `happy`.
  `no-tpm` shows the encryption page, and `existing-data` is about a disk with
  something on it.

- **With checks and the phone**, for lines 4 and 5. Use the `not-live` mock:

  ```bash
  mkdir -p /tmp/rune-mock
  /tmp/fishermand --mock --scenario not-live --socket-dir /tmp/rune-mock
  ```

  ```bash
  env -u TUNA_FISHERMAN_SOCKET -u TUNA_FISHERMAND_SOCKET \
      -u BOOTC_DEMO -u TUNA_INSTALLER_DRY_RUN \
      FISHERMAND_SOCKET_DIR=/tmp/rune-mock cargo run -- --backend daemon
  ```

  **Don't use `happy` or another scenario for this run.** They tell the frontend
  that it runs on live media. Without `BOOTC_DEMO`, a row picked on the
  language, keyboard or time zone page then changes this computer, whether it is
  live or not: the system's language or time zone, or the keyboard layouts. On
  GNOME and Pantheon the new list of layouts also drops the input method that
  line 4 needs. With `not-live`, these pages change nothing on the computer.

  **Don't press Restart or Power off** in this run: if the mock refuses, the
  frontend restarts or powers off the computer itself.

A full run against the mock does not reach every page (the image, network,
pre-release, terms and requirement pages, for example). Look at and listen to
those with `--page`.

## 1. Real session

Needs a logged-in session of that desktop. `--page` is enough, except for the
window itself, which you can check on any run.

1. Open the welcome page. The window opens whole on the screen, at about
   860×660 (COSMIC 900×680, XFCE 800×600, Pantheon 860×640).
2. Make the window smaller, larger and maximized, on the `disk`, `account`,
   `confirm` and `failed-log` pages. Nothing is cut off or overlaps; what
   doesn't fit scrolls.
3. Set the desktop's scaling to 100 %, a fraction such as 125 %, and 200 %.
   Text and icons are sharp, and every button can be reached.
4. Switch between light and dark, both before the start and while the window is
   open. Note whether the window follows. All text stays readable.
5. Turn on the desktop's high contrast setting. Text, borders, the focus ring,
   the chosen row and disabled buttons can all be told apart. A desktop with no
   such setting: write that in the results instead of ticking.
6. Go through every name of `--list-pages` once in one of these settings.

## 2. Orca

Start Orca **before** the installer. Sound must work.

1. Open each name of `--list-pages` with `--page`.
2. On each, Orca says the window and the page's heading. Read through the page:
   every button, row, switch and field is spoken with a name that says what it
   is, and its state (chosen, on, disabled). Warnings and errors are spoken.
   Passwords and passphrases are not read out as you type.
3. Do a rehearsal. On each new page and dialog, Orca says where you are without
   a mouse click. The erase countdown and the install progress are understandable
   and don't talk without end.

## 3. Keyboard only

Needs a rehearsal. Put the mouse away from the first page to the last.

1. Use Tab, Shift+Tab, the arrow keys, Space, Enter and Escape.
2. Every control can be reached, in an order that follows the page, and the
   focus is always visible.
3. The language, keyboard and time zone pages start in the search field, and the
   account page in the first field.
4. With the focus on no button, as on arrival or in a text field, Enter goes to
   the next page where the suggested button is Next. It never starts an install,
   restarts or answers a dialog. On a button that you moved the focus to, Enter
   presses that button.
5. A dialog opens with the focus on its safe button (such as Back), so Enter at
   once changes nothing. Escape closes a dialog and changes nothing.
6. Try it with `no-tpm` (passphrase) and `existing-data` (wipe or free space),
   through the recovery key page to the last page.

## 4. Input method

Needs a session with IBus or Fcitx 5 and a Japanese engine (Mozc or Anthy).

1. Start the input method, then a full run with checks, and go to the account
   page. `--page account` shows the fields but asks the backend nothing.
2. In **Full name**, type a name in Japanese and convert it. The text being
   composed shows in the field, the candidate window is next to it, and Enter
   that accepts a candidate does **not** go to the next page. Escape cancels the
   composition and keeps the rest.
3. The text arrives once, without doubled or lost letters. Backspace and the
   arrows work inside it.
4. Type Japanese in **Username** and **Computer name**. A name that isn't allowed
   is said to be wrong, and you can correct it.
5. With the input method still on, move to the password fields and type. No
   candidate window shows the password.
6. Also type in the search field of the language page.

## 5. Companion page on a phone

GNOME only: the other frontends don't offer it yet (`phone` in their `main.rs`). Needs a full run with checks (not `--page`, not `BOOTC_DEMO`), and a phone on the
same network. The computer must let port 8443 in. The button isn't there when
the medium's recipe lists steps without `qr_companion`.

1. On the account page, press the phone button. A QR code and an address show.
2. Scan the code. The phone warns about the certificate, which is self-signed;
   accept it. The form opens, in the installer's language, and fits the screen.
3. Try a short password and two that differ. The form says what is wrong.
4. Send a valid form. The phone says it is done, the dialog closes, and the
   fields on the computer hold what you sent.
5. Open the same link again: it is refused. Open the dialog, close it, and try
   its link: it no longer answers.
6. Then close the window. Don't go on to Install on a computer that matters.

## 6. The accessibility button

COSMIC and XFCE only. Use a throwaway machine: this changes the session. It needs the
`happy` mock without `BOOTC_DEMO`, because the button is only there on live media.

1. Press **Accessibility** on the first page and turn **Screen reader** on. Orca
   starts and reads the page. Turn it off: Orca stops.
2. Turn Orca on or off with the desktop's own shortcut or settings, and start the
   installer again. The switch shows what is true.
3. On COSMIC, pick each **Size of the display**. Every screen changes at once, each
   page can still be used at 200 %, and 100 % brings the first size back.

## What the other checks cover

These run without a desktop. The last column is what the machine, or a person, is for.

| Line | Automatic checks | Not covered by them |
|---|---|---|
| 1 | `capture.sh` pictures every `--page` (its `SCALE`, `THEME` and `SIZE` vary it) and `audit.py` fails a blank one. CI takes the default size, scale and theme | Real window managers, fractional scaling, switching themes live, high contrast, how it looks to a person |
| 2 | `screen-reader.py` reads the AT-SPI tree of every `--page`: names of controls, a heading, the fields | The speech, the reading order, what is announced on a change |
| 3 | The `tests.rs` of each frontend walk from the first page to the last with keys alone, against `fishermand --mock` with `no-tpm` (`shared/wizard/testing/keyboard_walk.rs`). One gap is asserted: on GNOME the arrows do not move between list rows | A visible focus, the order of the focus, the pages and controls off that way (image, network, `existing-data`, the phone, the stop question and others), a real window and compositor |
| 4 | `input-method.py` types Japanese with Fcitx 5 and Anthy, over XIM under Xvfb, into Full name, Username and Computer name of all six: it shows in the field while composed, Enter accepts it once and stays on the page, Escape drops a composition and keeps the rest. A GTK 3 entry is its control. It pictures the composition and the candidates, and no gap was found | IBus, Mozc, Wayland (text-input-v3), a real desktop and window manager, Fcitx's default of composing in a box of its own (the script turns on-the-spot on), where the candidate window is (pictured, not checked), Backspace and arrows inside a composition, the message for a name that isn't allowed, the password fields, the language search |
| 5 | Tests in `shared/wizard/src/companion.rs` talk to the server from the same computer | A real phone and browser, the QR code, the certificate warning, the firewall |
| 6 | `shared/wizard/src/tests.rs`: when the button shows, and what the new system is told | That Orca starts and stops, that the display changes |

The `Cargo Tests (rune)` workflow runs the cargo tests, `capture.sh`, `audit.py`,
`screen-reader.py` and `input-method.py`. To run the four scripts yourself, see
[the wizard's README](../../shared/wizard/README.md#tests).

Known gaps that the repository records:

- No person has tried IBus or Orca on a desktop
  ([`gnome-rune/README.md`](../../gnome-rune/README.md)).
- Nobody has tried the keyboard page's writing on a running Plasma
  ([`kde-rune/README.md`](../../kde-rune/README.md)). To try it, use a
  throwaway VM or KDE live media: do the run with checks but with the `happy`
  mock, pick a layout, and check that the layout changes. This writes `kxkbrc`
  on any Plasma session, not only a live one, so don't do it where you want to
  keep your layouts.
- The [review of the page pictures](../rune-page-review.md) was done by an agent,
  not a person.

## Filing a problem

One issue for each problem, in
[tuna-os/installer](https://github.com/tuna-os/installer/issues/new). A problem
seen on several desktops is one issue that names them all.

Title: `<desktop>-rune, <page>: <what is wrong>`, for example
`kde-rune, account: Enter on a candidate goes to the next page`.

```markdown
Found for #780, by hand or by CI, line <1-6>.

- Desktop and version:
- Commit:
- Page (name from `--list-pages`):
- Run (`--page`, rehearsal, or with checks; mock scenario):
- Settings (scale, theme, Orca or input method and version, phone and browser):

## Steps
1.

## Expected

## Actual
```
