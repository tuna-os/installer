# Pantheon frontend on Rune

`frontends/pantheon`, drawn by [Rune](https://github.com/anomalyco/rune) and rune-pantheon (a
crate of [rune-adwaita](https://github.com/hanthor/rune-adwaita)) instead of GTK and Granite. It
isn't shipped: the Python frontend is.

What the pages do is in `src/pages/`. The recipe, the branding, the catalog, fisherman and its
daemon come from `shared/rust` and `shared/wizard`, and the translations from
`frontends/pantheon/po`.

```bash
cd pantheon-rune
cargo test
TUNA_INSTALLER_DRY_RUN=1 cargo run    # replays an install, touches no disk
cargo run -- --page setup             # one page, filled for a picture
scripts/capture.sh target/debug/bootc-installer-pantheon /tmp/pages   # all of them, no display
```

The switches and variables are the Python frontend's: `--autoinstall RECIPE`, `--backend`,
`TUNA_INSTALLER_BACKEND`, `TUNA_INSTALLER_DRY_RUN`, `BOOTC_INSTALLER_FAKE_PROBE`. It needs
elementary's icons and Inter on the system. `Cargo.toml` names a commit of rune-adwaita, which
has to be one with rune-pantheon in it.

## Compared with GTK

`scripts/capture.sh` pictures the pages of `frontends/pantheon/tests/gui/capture-screens.py`,
filled the same way, at 760×560. The pictures in `frontends/pantheon/docs/screenshots` have
GTK's Default theme, because the runner has no elementary stylesheet. So these figures are
against the Python frontend run with stylesheet 8.2.2 and Granite 7.9.0, both built from source,
and Inter at 9 points. They say how many pixels differ visibly.

| Page | % | Page | % |
|---|---|---|---|
| welcome | 3.2 | wipe | 1.6 |
| language | 0.7 | setup | 1.6 |
| keyboard | 1.9 | identity | 1.5 |
| timezone | 2.6 | confirm | 2.3 |
| network | 0.6 | progress | 2.4 |
| prerelease | 1.2 | recovery | 2.0 |
| eula | 0.7 | handoff | 1.2 |
| source | 1.9 | done | 1.8 |
| rst | 1.6 | recovery, with a key | 2.6 |
| destination | 2.6 | cancelled | 2.1 |

What is left is mostly text: letters fall up to a few points further along a line, because Pango
also moves letters beside a space closer. The dots of a password are smaller, a list in a picture
shows no scrollbar, and the window's corners are square there.

## Different from the Python frontend

- An install with only a passphrase has no recovery page: fisherman makes no key for it.
- A disk with data and no room is erased only after a countdown.
- Going on past the memory or processor window doesn't start the app again.
- The recovery key leaves the clipboard after two minutes, and can't be copied before there is one.
- An error of the daemon goes to the terminal, and the page says it in a sentence.
- Next loses the focus when the confirm page opens, so that a second Enter erases nothing.

## Not there yet

No Flatpak, no CI, and no install in a VM. Nobody has run it against fishermand, on a Pantheon
desktop or with a screen reader. The dialogs and the windows for a computer that lacks something
have pictures, but were not compared with GTK's.
