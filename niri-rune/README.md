# niri-rune

The Niri frontend, drawn by Rune with `rune-dux` instead of Quickshell. It looks and works like
`frontends/niri`, which is still the one that ships. There is no Go backend: `shared/rust` and
`shared/wizard` do that work in the same process.

## Run

```sh
cargo run                            # the installer
BOOTC_DEMO=1 cargo run               # shows an install, and changes nothing
cargo run -- --page confirm          # one page, filled with made-up choices
```

`src/preview.rs` lists the names of the pages. `BOOTC_INSTALLER_FONT` and
`BOOTC_INSTALLER_CODE_FONT` replace the fonts.

## Check

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

One test installs with fisherman's mock daemon. It says that it was skipped unless
`FISHERMAND_BIN` names a build of `cmd/fishermand` from the fisherman repository.

`scripts/capture.sh BINARY DIR` makes the pictures that `frontends/niri/docs/screenshots` has,
without a display. Set `BOOTC_INSTALLER_PRODUCT_NAME` to the name in those. With DejaVu Sans, the
only font they were made with, this part of the pixels differs:

| Picture | Differs |
|---|---|
| 01-welcome | 0.66% |
| 02-session | 2.98% |
| 03-source | 1.55% |
| 04-disk | 1.23% |
| 05-encryption | 1.71% |
| 06-account | 1.19% |
| 07-confirm | 2.56% |
| 08-progress | 1.27% |
| 09-done | 0.70% |
| 10-recovery | 1.16% |
| 11-tour | 0.18% |
| 12-cancel-confirm | 0.94% |
| 13-cancelled | 0.57% |
| 14-offline | 1.95% |
| 15-rst | 1.54% |
| 16-wipe | 1.24% |
| 17-prerelease | 0.63% |
| 18-eula | 2.76% |
| 19-recovery | 1.30% |
| 20-handoff | 0.68% |
| 21-qr | 0.13% |
| 22-failed | 0.33% |
| average | 1.24% |

What is left is mostly how the edges of letters are drawn. Beyond that:

- 02: the Qt page is too tall for the window and pushes the buttons down. This one scrolls.
- 08 and 12: the step has its friendly name, which the shared progress reader gives and the QML
  doesn't when fisherman sends no step id.
- 12 and 19: the Qt script leaves the state of an earlier picture, so the count of steps is one off.
- 18: the Qt page shows an empty box where the terms belong. This one shows them.
- 06: Rune's dots for a password are smaller.

## Not here yet

- A Flatpak, an e2e driver and CI.
- It has not installed on real hardware or in a VM.
