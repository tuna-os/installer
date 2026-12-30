# GNOME frontend on Rune

The GNOME frontend, drawn by [Rune](https://github.com/anomalyco/rune) and
[rune-adwaita](https://github.com/hanthor/rune-adwaita) instead of GTK and
libadwaita. It isn't shipped: the Python frontend is, until this one does all it does.

It draws the same files, `bootc_installer/gtk/*.blp`, so a change to one of them shows in
both. What the pages do is in `src/pages/`. The recipe, the branding, the catalog and the
progress of fisherman come from `shared/rust`.

```bash
cd gnome-rune
cargo test
BOOTC_DEMO=1 cargo run                # replays an install, touches no disk
cargo run -- --page disk              # one page, filled for a picture
scripts/capture.sh target/debug/bootc-installer-gnome /tmp/pages   # all of them, no display
```

The switches and variables are the GTK frontend's: `--autoinstall RECIPE`, `BOOTC_DEMO`,
`BOOTC_CUSTOM_RECIPE`, `BOOTC_VIRTUAL_DISK`, `BOOTC_APP_ID`, `IGNORE_RAM` and `IGNORE_CPU`.

## Checks

| What | How |
|---|---|
| Every page drawn, and none blank | `gnome-rune/scripts/capture.sh`, then `gnome-rune/scripts/audit.py` |
| What a screen reader gets of each page | `gnome-rune/scripts/screen-reader.py`, on a live window |
| Welcome to Done through the real backend | `tests/e2e/run_gnome_rune.py`, on a build with `--features e2e` |
| The recipe of that, installed and booted in a VM | `.github/workflows/e2e-gnome-rune.yml` |
| The Flatpak | `.github/workflows/flatpak-gnome-rune.yml` |

The Flatpak is built without a network, from `gnome-rune/flatpak/cargo-sources.json`. Make that anew when
`Cargo.lock` changes, with
[flatpak-cargo-generator](https://github.com/flatpak/flatpak-builder-tools/tree/master/cargo),
and call the config in it `config.toml`:

```bash
python3 flatpak-cargo-generator.py Cargo.lock -o flatpak/cargo-sources.json
sed -i 's/"dest-filename": "config"$/"dest-filename": "config.toml"/' flatpak/cargo-sources.json
```

## Different from the GTK frontend

- There is no video during the install; Rune plays none. The picture and the store's code
  show instead.
- The log is saved into a folder that the user picks, under a name of its own. Rune has no
  dialog for a file to save.
- Going on past the memory or processor window doesn't start the app again.
- Only what is in view has a node for a screen reader. Moving the focus scrolls the rest in.

Dead keys work. Nobody has tried an input method such as IBus, or Orca itself, on a desktop.

## Compared with GTK

`tests/gui/capture-screens.py` and `scripts/capture.sh` picture the same twelve pages, filled
the same way. With libadwaita 1.5 at 990×690, 1.3 to 3.5% of the pixels of a page differ
visibly. These are the reasons:

- libadwaita 1.5 is older than what rune-adwaita looks like. It knows no `dimmed` style, and
  has bolder titles, a solid red Install button and narrower margins in rows.
- GTK breaks a centred text into lines of like length. The Rune that is used here fills each
  line.
- The search field has no focus when the page opens.
- The colour of the avatar and the end of the hostname are different on every run or machine.
