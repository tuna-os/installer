# TunaOS COSMIC installer design

This repository contains the libcosmic frontend for the
[fisherman](https://github.com/tuna-os/fisherman) bootc installation backend.
The frontend gathers and validates the user's choices, writes the fisherman
recipe, and presents the backend's progress and result.

## Flow

The pages follow `../../shared/flow/screens.yaml`. `Page::ORDER` in
`src/main.rs` has twenty-one pages: the eighteen screens of the shared flow
and three pages that only the legacy backend shows. A page with nothing to
show is skipped, not shown blank (see `page_visible`). `Page::flow_id()` is
the shared screen id; the one-shot readiness stamp writes the startup
page's id as `page=` on the first frame.

| # | Page | Screen id | Shows when |
|---|---|---|---|
| 1 | Requirements | `requirements` | A gate of the probe is not met. RAM and CPU offer "continue anyway". Firmware offers power off and the firmware setup. |
| 2 | Welcome | `try-or-install` | Always. **Try** quits the wizard, and the live session continues. |
| 3 | Choose a system | (legacy) `image` | Not on live media, and only when there is a choice. `../../shared/catalog/README.md` is the contract. |
| 4 | Language | `language` | Always. |
| 5 | Keyboard | `keyboard` | Always. |
| 6 | Time zone | `timezone` | Always. On the daemon backend it also has the location switch. |
| 7 | Network | `network` | Not on live media, and not when this computer can copy its own system. |
| 8 | Disclaimer | `prerelease` | `RELEASE_TYPE` of os-release is `pre-release` or `experiment`. |
| 9 | Terms of use | `eula` | The medium has `/usr/share/tuna-installer/eula.xml`, or the file that `TUNA_EULA_FILE` names. The box holds Continue. |
| 10 | Intel RST | `rst` | The daemon reports Intel RST. The page warns and continues. |
| 11 | Select a disk | `disk` | Always. |
| 12 | Existing data | `wipe-or-free` | Daemon backend: the disk has data and free space. |
| 13 | Disk encryption | `encryption` | Daemon backend: only with no TPM 2.0, and only the passphrase type. Legacy backend: always, four types. |
| 14 | Options | (legacy) `options` | Legacy backend: the filesystem. |
| 15 | Account | `account` | See "The first user". |
| 16 | Tour | (legacy) `tour` | The selected image has slides. |
| 17 | Confirm | `confirm` | Always. Its button is the destructive one. |
| 18 | Installing | `install` | After Confirm. **Cancel** asks first. The slug of the page is `installing`. |
| 19 | Recovery key | `recovery-key` | The install ended well and the disk is encrypted. The key, a QR code and a box that holds **Done**. |
| 20 | Handoff | `handoff` | The install ended well. |
| 21 | Finished | `done` | Always. Three states: installed, cancelled and failed. |

A pick on the language, keyboard and time zone pages changes the live
session through `localectl` and `timedatectl` (best effort, never a gate)
and goes to the installed system. On live media the settings of the live
session are the choice until the person picks a row (#651): their rows have
the check mark, and the installed system gets them.

The **Exit** button in the header asks first. During a legacy install it
signals the process group of the wrapper and then quits, so no root install
stays behind.

There is no phone companion. The COSMIC port sent the account password
over plain HTTP on the LAN, and #293 removed it.

The header bar shows the current step and overall progress. Navigation is
reversible through Confirm. After the install starts, no page offers Back.

## The two backends

`fishermand::use_daemon()` reads the switch one time for each process.

| `TUNA_INSTALLER_BACKEND` | Backend |
|---|---|
| `daemon` | The `fishermand` Varlink daemon. |
| `legacy` | The recipe on the stdin of `fisherman -`. |
| `auto`, or not set | The daemon when its socket is there. If not, the legacy backend. |

`../../shared/backend/README.md` is the full rule: the aliases, and the
variables that move the sockets. The capture mode and the unit tests do not
follow the socket.

On the daemon backend:

- `Probe` and `Requirements` give the disks, the TPM, Intel RST, live media
  and the handoff mode.
- `Validate` checks the fields. The problems come back as data. The
  confirm page sends the whole config (`partial: false`). A problem holds
  **Install**, and so does a daemon that does not answer. The page does not
  ask the `fisherman` command for a plan or a source check.
- The daemon installs encrypted only and refuses `none`
  (tuna-os/fisherman#521). With a TPM 2.0 the disk seals with no prompt
  and no page. With no TPM the encryption page asks for a passphrase two
  times, and offers no other type. An empty passphrase holds Continue.
  The legacy backend keeps its four types.
- `installMode` is the pick of the existing-data page. When that page does
  not show, the mode is `erase`: an empty disk, or a disk with no free
  space. Confirm says which of the two happens to the data.
- A disk that cannot keep its data (no free space, or a partition table
  that is not GPT) is a forced erase. Confirm then holds **Install** for
  three seconds each time the page opens, and the button shows the
  seconds that are left.
- `ConfigureTarget` gets the user, the hostname, the locale, the keymap and
  the time zone before `Install`. It gets `privacy.locationServices` only
  after the user moved the location switch.
- `Install` streams the events. **Cancel** sends `Cancel` on a second
  connection. The page leaves only on the terminal event.
- A failed install shows the daemon's `reason` in words: `device_lost`,
  `repart_failed`, `luks_failed`, or that the daemon does not answer. The
  step id says whether the disk changed. **Try again** goes back to Confirm.
- The recovery-key page calls `MakeRecoveryKey` when it opens and `Enroll`
  on **Done**. With no key the page offers **Try again** and no **Done**.
- The handoff page shows the mode of `Probe` (`migrate`, `soft_reboot` or
  `reboot`; an unknown mode is `reboot`). **Continue** calls `Handoff` with
  no mode. A failure offers **Close** and **Restart**.

The legacy backend keeps its pages and its recipe. It has no data facts,
so it does not show the RST and existing-data pages.

## The first user

The installer makes the first user. That is the rule of tunaOS: its images
ship the first-boot tool of KDE and mask the unit of that tool, because
each installer frontend makes the account.

The wizard skips the account page in two cases only:

- The catalog says that the image makes its own first user
  (`needs_user_creation: false`).
- On the daemon backend, the medium sets `TUNA_FIRSTBOOT_TOOL` to the
  name of a first-boot tool: `cosmic-initial-setup`, `plasma-setup` or
  `gnome-initial-setup`. The four native frontends read the same list.
  Confirm, handoff and the finished page then say that the account comes
  at the first start. An empty value, `none` and a name that is not in
  the list keep the account page.

The wizard does not look for `cosmic-initial-setup` on the medium. A tool
that is installed does not prove that it runs and makes a user. A skip on
that evidence installs a system that nobody can sign in to.

## How fisherman runs

`offline::fisherman_argv` is the one resolver. Probe, validation and install
all use it.

| Where | Probe and validation | Install |
|---|---|---|
| Native | `/usr/local/bin/fisherman ...` | `bash -c 'pkexec /usr/local/bin/fisherman -; exit $?'` |
| Native, live media | the same | `bash -c 'sudo -n /usr/local/bin/fisherman -; exit $?'` |
| Flatpak | `flatpak-spawn --host <staged> ...` | `flatpak-spawn --host bash -c "pkexec '<staged>' -; exit $?"` |

In a Flatpak, `<staged>` is `$XDG_CACHE_HOME/bootc-installer/fisherman`: a
copy of the packaged `/app/bin/fisherman`. The installer compares its
SHA256 with the answer of `sha256sum` on the host before it runs the file.
The path never comes from `HOME/.cache`.

## COSMIC integration

The app implements `cosmic::Application` and uses libcosmic widgets, spacing,
colors, and the user's active accent. Structural colors come from the COSMIC
theme rather than fixed RGB values so that light and dark themes remain
legible. The destructive action and status text use the corresponding COSMIC
semantic styles.

The layout is a centered, single-column wizard. Device choices use COSMIC list
items, configuration choices use settings sections, and the installation log
uses monospaced text. Copy is short, factual, and sentence case.

The window opens at 1000x700. Its minimum is 880x560. The spec default is
360 px wide. We keep the larger minimum on purpose. The compositor opens a
window at two thirds of a small screen, and below 880x560 the pages were cut
off. The pages are not condensed yet, so we cannot lower the minimum.

A pick row (image, language, keyboard, wipe or free, disk) is a focusable
list button. Tab reaches it, and Enter picks it. A check marks the
chosen row.

## Product and installation data

The product name, the hostname seed and the default image come from the
branding resolver (`src/branding.rs`, `../../shared/branding/README.md`).
Live media is fisherman's answer (`live.is_live` of the probe). The recipe
then has no `image`, and fisherman installs the booted image without a
download. The catalog leaf of that image still gives the bootloader, the
composefs flag, the filesystem and the account rule. The recipe leaves
`additionalImageStores` out: fisherman finds the stores of the host.

## Capture mode

Setting `TUNA_CAPTURE_DIR` replaces disk and installation data with fixtures
and renders every screen for the
[GUI walkthrough](docs/gui-walkthrough.md). Capture mode refuses
`StartInstall`, so generating documentation cannot start fisherman or modify a
disk. The harness reads back the frame presented by wgpu and rejects blank or
nearly blank renders.

The CI capture runs under Xvfb with Mesa lavapipe. See the walkthrough and the
`capture` recipe in `justfile` for local prerequisites and commands.

## Accessibility and quality

Controls use explicit labels and disabled states to prevent incomplete input
from advancing. Theme-derived semantic colors preserve contrast across COSMIC
themes. Changes to the wizard should be checked with keyboard navigation and
by reviewing all generated screens in both the ordinary and variant-branded
capture artifacts.

### Names for the screen-reader and the shared harness

CI gates these names. The "dump the AT-SPI tree" step of
`screenshots-cosmic.yml` runs `tests/atspi-dump.py` with `--require-child`,
`--require-names`, `--require-fields` and `--require-controls`. It fails unless
a step header, **Continue** and **Back** are each found on at least one
captured page, and unless each text field of the account page is in the tree
with a text field role. It also fails unless the tree has a progress bar with a
name, each checkbox, and two rows of each pick list. The install source radios
and the location switch are not gated, because the capture may not show them. The job summary
lists every header seen. When a name is missing, it also lists the roles and
names that are in the tree.

Decision for the shared harness: it may identify a COSMIC page from the AT-SPI
header `Step {n} of {total} · {title}`, and find buttons by role and name. OCR
stays as the fallback when no header is found.

State before the `iced_winit` patch, measured on 2026-12-19, run 50530263207
of `screenshots-cosmic.yml` (`tests/atspi-dump.py --watch`, artifact
`atspi-cosmic`): the tree held only
the application node `tuna-installer-cosmic` and one frame with an empty name
and no children, and it did not change through the capture. None of the names
below (the header `Step {n} of {total} · {title}`, **Continue**, **Back**,
**Done**, **Try again**, the recovery key) were exposed. The `a11y` feature
(accesskit) is on in `Cargo.toml`. The dump script now also reports an empty
tree in the job summary, records `childCount` read on each frame, and takes a
final sample (`-final.json`) after the app has stayed on one page for 3 s, to
rule out a cache artifact or a timing race.

#### Why the tree was empty (confirmed) and the local fix

The hypothesis is confirmed in the exact libcosmic `Cargo.lock` pin,
`43a50cb6f5af18fa6cbea535fb46460a3c5cd573`, including its `iced/` submodule:

1. `iced/winit/src/a11y.rs:16-30` handles the initial tree request by returning
   only a `Role::Window` node. The pinned `iced/winit/src/lib.rs:637-666`
   creates its activation handler with an empty title. The widget tree is not
   in this initial response.
2. The pinned `iced/winit/src/lib.rs:1213-1226` draws the UI but never calls
   `a11y_nodes`. The only use of `a11y_enabled` is the assignment at
   `iced/winit/src/lib.rs:1638-1640`; there is no call to the adapter's
   `update_if_active`. `iced/runtime/src/user_interface.rs:607-615` exposes
   `UserInterface::a11y_nodes`, but the pinned shell has no caller. The source
   behavior explains the measured empty frame.
3. This frontend carries a local copy of that `iced_winit` crate in
   `patches/iced_winit/`. When accessibility is enabled, it requests a redraw,
   calls `a11y_nodes` after each draw, and sends the resulting tree to the
   window adapter via `update_if_active`. `native/cargo-patch.toml` applies
   this patch only to native builds; the browser build keeps its independent
   pins in `web/cargo-patch.toml`.
   The AccessKit handlers run on another thread, so they wake the event loop
   after they queue a message; a screen reader started on an idle window gets
   the tree without waiting for input.
4. The screenshot workflow fails if the capture has no non-window nodes
   (`--require-child`) or if a gated name is missing (`--require-names`). It
   also passes `--require-page-titles`: the run fails, and names the pages, if
   a page of `Page::ORDER` has no step header in any dump. The script reads
   the pages and their titles from `src/main.rs` and `src/ui.rs`. A page that
   shows no header by design goes in `PAGES_WITHOUT_HEADER` in the script,
   with the reason; there is none today.

The tree reports the widget that has keyboard focus, so a screen reader gets a
focus change when the user presses Tab. The window is the focused node when no
widget has focus.

The pinned libcosmic `text_input` and `secure_input` have no `a11y_nodes`.
This frontend supplies them: `Field` in `src/a11y.rs` wraps each text field in
`src/ui.rs` and publishes one node with the id of the field. The node has the
role, the visible label, the placeholder, the bounds and the Focus action. A
plain field also has its text as the value. A password field never has a value,
also when the user made the text visible: `Field::password` does not take the
secret. Wrap each new text field the same way.

A Focus request of the screen reader moves the focus in two steps. The pinned
widgets do nothing with the request, and `text_input` clears an old focus only
when the interface is rebuilt. Two widgets would then have the focus, and the
next key would go to the wrong one.

1. Each `Field` and each `Check` handles the request at once: the one that it
   names takes the focus, and every other one gives it up.
2. `subscription()` in `src/main.rs` turns the request into
   `Message::FocusRequested`, which runs the focus operation over the whole
   window. This also moves the focus from and to a button, for example
   **Exit** in the header.

A Click request of the screen reader presses only the control that it names.
The button of the pinned libcosmic does not compare the id of the request with
its own id, so the first button in the window would take every Click. The
patched shell therefore keeps the request from the widgets (`update` in
`patches/iced_winit/src/a11y.rs`): it moves the keyboard focus to the target,
checks that the target has it, and sends Enter. It never makes a mouse click
from the bounds of a node, because a scrolled page can put another control
there. A request for an unknown or disabled target, or for one that cannot take
the focus, does nothing. A control answers a Click only when it is in the tree
with the Click action, takes part in the focus operation, and acts on Enter.

The pinned `checkbox`, `toggler` and `radio` take no focus and no key, so only
a pointer changes them. `Check` in `src/a11y.rs` wraps them:

| Constructor | Used for | Role | Enter, Space or a Click request |
|---|---|---|---|
| `Check::new` | the licence, the recovery key acknowledgement, **Show passphrase** and **Show passwords** | checkbox | inverts the state |
| `Check::switch` | the location services switch on Time zone | switch | inverts the state |
| `Check::radio` | the two install source options on Confirm | radio button | picks that option, also when it is already picked |

The pinned widget still draws the control and handles the pointer. `Check` adds
these parts:

- The keyboard focus, with a ring in the accent colour around the control. Tab
  and Shift+Tab reach it, and Enter or Space activates it.
- One node with the role, the visible label, the toggled state and the bounds.
  The detail line of a switch or a radio is the description. The node has the
  Focus and Click actions. A disabled control is marked as disabled, has no
  actions and takes no focus. The pinned `radio` cannot be disabled.

Each radio is its own Tab stop. The arrow keys do not move between the radios of
a group; that is not implemented.

Wrap each new control of these kinds the same way, and keep its id in a static
beside `EULA_ACCEPT_ID` in `src/ui.rs`. `Id::new` gives a new number each time,
also for the same name, and that number is the id of the node. An id made in the
view would change in each rebuild, and a request for the node of an older tree
would do nothing.

The pinned `secure_input` can draw its own show/hide button, but that button has
no node and Tab does not reach it. Every `secure_input` here gets `None` as its
toggle message, so the button is not drawn. One checkbox below the two fields
shows the text of both: **Show passphrase** on Disk encryption, only while the
choice needs a passphrase, and **Show passwords** on the account page. Do the
same for each new password field.

The pinned linear progress bar has no `a11y_nodes` either. `Control` in
`src/a11y.rs` wraps each bar of the network, disk and install pages in
`src/ui.rs`. It publishes one progress indicator node with the bounds, the
visible label and a number from 0 to 100, or no number while it is not known.
A progress bar is read-only: it takes no focus and offers no action on purpose.

A bar has no usable id of its own, so the node has an id from
`a11y::node_id`. Make a new one there, as a `static`. Do not call `Id::new` in
view code: it takes a new number at each call, also for the same name, and the
number is the id of the node. The screen reader would get a new control in each
frame.

The pinned `ListColumn` makes the button of a pick row itself, with no name and
no selected state. `PickList` in `src/a11y.rs` wraps the list and adds them.
Each row of the image, language, keyboard, time zone, disk, install mode,
encryption and filesystem lists is one radio button node: its title is the name,
its caption is the description, and it is checked and selected when it is the
chosen row. The node
keeps the id of the button, so the keyboard focus is reported on it and a Click
request picks that row and no other. Make each new list of rows with `pick_list`
in `src/ui.rs`, which draws the rows and names them from the same text. Do not
use the pinned `dropdown`: it takes no focus and handles no request, so neither
the keyboard nor a screen reader can operate it. The test `no_page_has_a_control_without_a_name` builds
every page and fails on a control with no name.

In the screenshot job, `tests/atspi-dump.py --require-controls` looks for these
controls in the live AT-SPI tree: a progress bar, the four checkboxes, and the chosen row and one other row of each pick list, each
checkbox and row with its state. Its row names come from the capture fixtures
in `src/capture.rs`, so change both together.

The small step bar in the header (`header_end` in `src/main.rs`) has no node on
purpose: the header text already says the step and the number of steps.

The tests in `src/a11y.rs` and `src/ui.rs` operate the controls in the real
pages, but without a window or an AT-SPI bus. The screenshot job reads the live
tree and operates nothing in it.

Secondary: even with a populated tree, icon-only buttons and containers
without `.id()`/`.name()` may remain unnamed. Text and button widgets set
names from their content.

The list below describes names set by the frontend (`src/main.rs` and
`src/ui.rs`). CI checks the step header of every page, and **Continue** and
**Back**, each on at least one page.

- The header shows `Step {n} of {total} · {title}` (`header_start` in
  `src/main.rs`), where `{title}` is `Page::title()` (a message id of
  `ui::copy` passed through `i18n::tr`). A harness that classifies a page by
  its text in the tree can match that title (for example, in the C locale,
  `Welcome` for `TryOrInstall` and `Installing` for `Installing`).
- `Page::flow_id()` defines the shared screen id from
  `../../shared/flow/screens.yaml` in code (`TryOrInstall` has
  `try-or-install`; `Installing` has `install`), but `flow_id()` is not
  exposed in the AT-SPI tree. The readiness stamp
  (`$XDG_RUNTIME_DIR/tuna-installer-ready`) writes `page=<flow_id>` via
  `readiness::stamp_first_frame`, which is one-shot on the first frame
  (`STAMPED` in `src/readiness.rs`), so `page=` only identifies the
  initial startup screen (`requirements` or `try-or-install`) and does not
  update when navigating to later pages.
- Buttons carry their label as the name (**Continue**, **Back**, **Done**,
  **Try again**). One name can belong to more than one node, as the
  shared test contract says, so match `role=button` and sensitive.
- The recovery key is a label whose name is its text. Match it by shape.

Still to check on a live frontend: that the QR code has a text alternative.
