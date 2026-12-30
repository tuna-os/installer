# KDE frontend on Rune

The KDE frontend, drawn by [Rune](https://github.com/anomalyco/rune) and rune-plasma, a
toolkit of [rune-adwaita](https://github.com/hanthor/rune-adwaita), instead of Qt and
Kirigami. It isn't shipped: the frontend in `frontends/kde` is.

The pages are in `src/pages/`, their order in `src/steps.rs`, and what the choices lead to in
`src/installer.rs` and `src/run.rs`. The recipe, the branding, the catalog, the daemon and the
progress of fisherman come from `shared/rust`, and the run of the command from
`shared/wizard`. The messages are those of `frontends/kde/i18n`.

```bash
cd kde-rune
cargo test                                                   # FISHERMAND_BIN adds the daemon
BOOTC_DEMO=1 cargo run                                       # replays an install, touches no disk
cargo run -- --page disk                                     # one page, filled for a picture
scripts/capture.sh target/debug/bootc-installer-kde /tmp/kde # all of them, no display
```

The variables are the Qt frontend's, and two more: `BOOTC_DEMO`, and `BOOTC_INSTALLER_ICON_DIR`,
a folder with the icon that the branding names, when no icon theme has it. The Breeze icon
theme and Noto Sans must be installed.

`FISHERMAND_BIN` is the path of a fishermand, which the tests run with `--mock`. Without it
they skip four walks and say so.

## Not here yet

- A Flatpak, a job in CI, and the end-to-end test in a VM.
- Nobody has tried a screen reader, an input method, or a real Plasma session.

## Different from the Qt frontend

- Dots of a hidden password are smaller. Rune has no other mark.
- Long lines of the log wrap. The words that the shared code puts in it are English only.
- What fisherman writes to its error output has no `[stderr]` before it.
- The question whether to stop has the keyboard on "Keep Installing" at first.
- The QR code has another mask pattern. It says the same.

## Compared with Qt

`scripts/capture.sh` fills the pages as `frontends/kde/tests/capture.cpp` does, and
`scripts/compare_images.py` of rune-adwaita compares them with
`frontends/kde/docs/screenshots`. With the icons of Breeze 6.20 (`BREEZE=folder`, which holds
`icons/breeze`), this share of the pixels of a page differs visibly:

| Page | | Page | |
|---|---|---|---|
| requirements | 0.21% | encryption | 0.84% |
| tryorinstall | 0.29% | account | 0.91% |
| language | 0.52% | confirm | 0.60% |
| keyboard | 1.89% | install | 0.82% |
| timezone | 2.10% | recovery | 1.27% |
| network | 0.39% | handoff | 0.37% |
| prerelease | 0.51% | done | 0.40% |
| eula | 0.93% | cancel-confirm | 1.39% |
| rst | 0.65% | cancelled | 0.49% |
| disk | 0.61% | failed | 0.36% |
| wipefree | 0.28% | recovery-qr | 2.34% |

The average is 0.83%.

Most of it is the edges of letters. Else:

- The Qt pictures were made without the desktop style that Plasma has, so buttons and fields
  look like Qt's Fusion style with Breeze's colours. This looks like the pictures.
- The Qt pictures show a piece of the confirm page under the pages after it, and no list of
  what the computer lacks on the requirements page. Both are mistakes of the capture.
- The lists of keyboards and time zones are scrolled 4 points further.
- Dialogs have a shadow. The ones in the Qt pictures have none.
