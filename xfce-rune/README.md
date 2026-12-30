# Xfce frontend on Rune

The Xfce frontend, drawn by [Rune](https://github.com/anomalyco/rune) and `rune-xfce` of
[rune-adwaita](https://github.com/hanthor/rune-adwaita) instead of GTK 3. It isn't shipped:
the Python frontend in `frontends/xfce` is.

It has that frontend's pages, rules and messages, and its translations from
`frontends/xfce/po`. The recipe, the branding, the catalog, the daemon and the progress of
fisherman come from `shared/rust` and `shared/wizard`.

```bash
cd xfce-rune
cargo test
TUNA_INSTALLER_DRY_RUN=1 cargo run      # replays an install, touches no disk
cargo run -- --page destination         # one page, filled for a picture
scripts/capture.sh target/debug/bootc-installer-xfce /tmp/pages   # all of them, no display
```

The switches and variables are the GTK frontend's: `--autoinstall RECIPE`,
`--backend daemon|legacy`, `TUNA_INSTALLER_BACKEND`, `TUNA_INSTALLER_DRY_RUN`,
`TUNA_EULA_FILE`, `IGNORE_RAM` and `IGNORE_CPU`. For `--page`, the names are in
`src/pages/mod.rs`, and `recovery-key`, `cancelled` and `requirements-ram`, `-cpu` or `-uefi`.

## Different from the GTK frontend

- It looks like GTK's own theme, Adwaita, light or dark. It doesn't read the GTK theme that
  the user picked in Xfce.
- On the daemon, a disk with data and no room for a second system can be picked. The install
  then asks once more, with a countdown. The GTK frontend has that question, but no way to it.
- On the daemon the command line of fisherman isn't asked for a plan.
- A dry run shows an example recovery key, so that an encrypted install gets to its end, and
  turns nothing off.
- After a page changes no button has the focus, so a second press of Enter can't start the
  install.
- No letters to press with Alt, and a password is shown as smaller dots. Rune has neither.
- A logo must be an SVG.

## Not there yet

- A Flatpak, a desktop file and workflows.
- A run with the real fisherman or its daemon. The tests have the shared recipe fixture and a
  stand-in for the daemon.
- A try with a screen reader or an input method on a desktop.

## Compared with GTK

`scripts/capture.sh` pictures the twenty screens of `frontends/xfce/docs/screenshots`, filled
the same way. This is how many pixels differ visibly from those, at 800×600 with
`BOOTC_INSTALLER_PRODUCT_NAME=TunaOS`:

| Screen | Differs |
|---|---|
| 01-welcome | 1.61% |
| 02-language | 0.63% |
| 03-keyboard | 1.30% |
| 04-timezone | 2.33% |
| 05-network | 0.39% |
| 06-prerelease | 1.04% |
| 07-eula | 0.48% |
| 08-source | 0.88% |
| 09-rst | 1.04% |
| 10-destination | 2.15% |
| 11-wipe | 1.35% |
| 12-setup | 1.33% |
| 13-identity | 1.27% |
| 14-confirm | 1.71% |
| 15-progress | 1.26% |
| 16-recovery | 1.50% |
| 17-handoff | 0.94% |
| 18-done | 1.31% |
| 19-recovery | 1.98% |
| 20-cancelled | 1.39% |

The average is 1.29%. The GTK frontend itself, pictured on another computer, differs by 1.01%.
What is left is the hinting of the letters, the lists of keyboards and time zones, which are
the computer's, the arrows on the first page and the eye in password fields, which are another
version of the icon theme, and the button for the QR code, which the committed pictures lack
because a Python module was missing.
