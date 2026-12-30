# Niri installer test contract

The shared contract lives in `shared/flow/README.md` ("Test contract").
The harness dumps the AT-SPI tree in the guest and clicks from the host
with QMP `input-send-event`. This page says what that means for this
frontend. Its toolkit is Quickshell on Qt Quick.

## What the harness asserts today

Each interactive element carries an `objectName`. The list includes
tryButton, installNowButton, rstContinueButton, wipeFreeRow, wipeEraseRow,
wipeContinueButton, prereleaseContinueButton, eulaAckButton,
eulaContinueButton, recoveryKeyLabel, recoveryQrButton, recoveryQrOverlay,
recoveryQrDoneButton, recoveryContinueButton, handoffContinueButton,
handoffNotNowButton, handoffRebootButton, handoffRetryButton,
privacyLocationRow, sessionNextButton and accountNextButton.

The harness reads each screen from its text. Each page has its own title.
The recovery key matches the shape
`^[a-z]{6,10}(-[a-z]{6,10}){7}$`. Buttons match by label.

`tests/gui/capture-screens.py` drives the real `ui/installer.qml`
offscreen under PyQt6. Backend answers come from stubs. The script asserts
per frame: the button that leaves each step is visible and on screen, the
key is in the rendered text, Continue stays held until acknowledgement,
the QR dialog opens, and the stubbed handoff answers through the entry
call. Run it with `python3 tests/gui/capture-screens.py /tmp/shots`.

## Accessible names

These are the QML `Accessible.*` values. `check_accessible_names()` in
`tests/gui/capture-screens.py` holds them (#753). Not all of them reach
AT-SPI: rely there only on what the checked result below lists as present.
The names are the English ones; other locales translate them.

| Element | Name |
|---|---|
| Session fields | `Keyboard`, `Language`, `Timezone` |
| Source filter | `Search images` |
| Encryption fields | `Passphrase`, `Confirm passphrase` |
| Account fields | `Username`, `Full name`, `Password`, `Password again` |
| Hostname field | `Hostname` |
| Install log | `Install log` |
| Tour arrows | `Previous slide`, `Next slide` |
| Recovery QR code (graphic) | `Recovery Key QR Code` |
| Buttons | their label |
| List rows | their first line |
| Page title (one heading per page) | its text |
| Overlay cards (dialogs) | their title |

The step dots and the QR modules are ignored.

## AT-SPI status: checked, partly exposed

Checked on 2026-12-30 in
[run 52690772120](https://github.com/tuna-os/installer/actions/runs/52690772120)
of `screenshots-niri-gpu.yml` on `dev` (real niri and Quickshell, mock
daemon, 14 captured pages).

- With `QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1`: the tree was not empty (14 ok,
  0 empty, 0 failed).
- Without it: the tree was empty (0 ok, 1 empty, 0 failed; `IsEnabled=False`,
  no application on the bus). **The harness must set the variable.** This
  was one dump of the first page. A session that enables accessibility
  itself (`IsEnabled=True`) was not tried.

No dump failed, but all 14 dumps with the variable are incomplete. The only
reported reason is "a child could not be read", on the one container of the
controls and on each button and list row. The cause is not known. So a name
that was not seen is not proven absent.

### What the harness may rely on

- Buttons, by label: `Back`, `Cancel`, `Close`, `Continue`, `Copy log`,
  `Copy to clipboard`, `Firmware setup`, `Get started`,
  `I have read and accept the Terms of Use`, `I have saved my recovery key`
  (`✓  I have saved my recovery key` once ticked), `Install`, `Install now`,
  `Network settings`, `Not now`, `Power off`, `Recheck`, `Restart`,
  `Restart now`, `Retry`, `Show QR Code for Recovery Key`, `Take a tour`,
  `Try Fedora Linux 45 (Container Image)`.
- List rows, by first line: `Install Fedora Linux 45 (Container Image)`,
  `Install to Free Space`, `Mock NVMe 512`, `Mock USB Stick`, `Passphrase`,
  `TPM`, `TPM + passphrase`, `Use Entire Disk`.

The product and disk names come from the run's image and mock daemon.

A name in the tree does not mean that its control is on screen. The dumps
hold buttons and rows of other steps: the first page already has `Back`,
`Continue` and `Copy log`, and `Continue` occurs many times. The dump records
only role and name, so whether states or positions tell them apart is not
checked. Read the current screen from OCR.

Of the literal names in the table, only `Passphrase` was seen, and it is the
encryption choice row (a list item), not the `Passphrase` field.

### Known gaps: on a captured page, not in the tree

Use key events and OCR for these.

- `Keyboard`, `Language`, `Timezone` (Session).
- `Username`, `Full name`, `Password`, `Password again` (Account).
- `Hostname` (Confirm).
- `Install log` (Installing).
- The `Show passwords` button (Account) and the `Location services` row
  (Session), although other buttons and rows are exposed.
- Page titles: no dump has a node with the heading role.

### Not checked: on no captured page

These were not seen either. Use key events and OCR until a run shows them.

- `Search images`.
- The `Passphrase` and `Confirm passphrase` fields (the run kept TPM).
- `Previous slide`, `Next slide` (the tour was not opened).
- `Recovery Key QR Code` (the overlay was not opened).
- Overlay cards: no dump has a node with the dialog role, but no overlay was
  open in any capture.

To check again, dispatch `screenshots-niri-gpu.yml`. `tests/gpu/atspi-dump.py`
writes the trees and `atspi-report.md` to the `gui-screenshots-niri-gpu`
artifact.

## Fallback for what AT-SPI does not expose

`scripts/installer-walkthrough.py` already drives installs with QEMU key
events and OCR. For every control, title and dialog that the result above
does not list as present, and for the whole screen if the tree is empty, this
frontend falls back to that. Send keys from the host with QMP
`input-send-event` on a USB tablet: Wayland refuses input that a program
inside the guest sends. Read the screen from OCR of the header and the button
labels. Match the recovery key by shape, never by node name. The screenshots
in `docs/screenshots/` are the OCR reference set: one per screen, rendered
from the same QML the installer ships.
