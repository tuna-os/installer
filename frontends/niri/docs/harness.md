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
`tests/gui/capture-screens.py` holds them (#753). The harness may rely on
them over AT-SPI only after the check below passes. The names are the
English ones; other locales translate them.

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

## AT-SPI status: unchecked

No one has checked whether Quickshell exposes Qt Quick accessibility over
AT-SPI. The test above reads the QML scene under PyQt6, not Quickshell and
not the AT-SPI bus. So it says nothing about exposure.

To check it, dispatch `screenshots-niri-gpu.yml`. It runs real niri and
Quickshell, and `tests/gpu/atspi-dump.py` dumps the AT-SPI tree of each
captured page with `QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1`, and of the first
page without it. The job log and `atspi-report.md` in the
`gui-screenshots-niri-gpu` artifact list the names of the table above that are
present or missing. "Dump tool failed" says nothing about Quickshell, and
"not seen (some dumps are incomplete)" does not show that a name is absent. Record
the result here, and whether it needs that variable. Until then, use the
fallback below.

## Fallback if AT-SPI is absent

`scripts/installer-walkthrough.py` already drives installs with QEMU key
events and OCR. If the AT-SPI tree is empty, this frontend falls back to
that. Send keys from the host with QMP `input-send-event` on a USB tablet:
Wayland refuses input that a program inside the guest sends. Read the
screen from OCR of the header and the button labels. Match the recovery
key by shape, never by node name. The screenshots in `docs/screenshots/`
are the OCR reference set: one per screen, rendered from the same QML the
installer ships.
