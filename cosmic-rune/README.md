# COSMIC frontend on Rune

The COSMIC frontend, drawn by [Rune](https://github.com/anomalyco/rune) and rune-libcosmic, a
crate of [rune-adwaita](https://github.com/hanthor/rune-adwaita), instead of libcosmic. It isn't
shipped: `frontends/cosmic` is.

The pages are in `cosmic-rune/src/pages/`, and what they do is in `cosmic-rune/src/app.rs` and
`cosmic-rune/src/install.rs`. The rules, the recipe, the branding and both backends come from
`shared/rust` and `shared/wizard`. The words and their translations are the ones of
`frontends/cosmic/i18n`.

```bash
cd cosmic-rune
cargo test
BOOTC_DEMO=1 cargo run                # replays an install, touches no disk
cargo run -- --page disk              # one page, filled for a picture
scripts/capture.sh target/debug/bootc-installer-cosmic /tmp/pages   # all of them, no display
```

`BOOTC_INSTALLER_FAKE_PROBE=shared/probe/fixtures/laptop.json` gives the demo some disks on a
computer without fisherman.

## Not there yet

- No Flatpak, no workflow, no end-to-end test in a VM, and no build for a browser.
- Neither backend has run an install with it. The tests replay what they say.
- The accent colour and the theme of a COSMIC desktop are not read, only dark or light and the
  accent that the desktop portal gives.
- No screen reader was tried on it.

## Different from the libcosmic frontend

- In a list, Tab goes to the chosen row and the arrow keys to the others. In libcosmic every row
  is a stop for Tab.
- The recovery key leaves the clipboard after two minutes.
- A long placeholder is cut at the edge of its field, and not after the last word that fits.

## Compared with libcosmic

`cosmic-rune/scripts/capture.sh` makes the 27 pictures of `frontends/cosmic/docs/screenshots` that
its last run made (the other 12 there are older). At 1000×700, 0.12% of the pixels differ visibly
on average and 0.38% on the welcome page, the most. It is mostly the edges of letters and of the
logo.
