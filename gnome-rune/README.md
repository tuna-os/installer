# GNOME frontend on Rune

Draws the pages of [`shared/wizard`](../shared/wizard/README.md) with
[Rune](https://github.com/anomalyco/rune) and
[rune-adwaita](https://github.com/hanthor/rune-adwaita). What a page says and does is there,
not here. It isn't shipped: the Python frontend is. Its Flatpak has the app id and command of the shipped one
(`org.bootcinstaller.Installer`, `bootc-installer`), so the two can't be installed side by side.

```bash
cd gnome-rune
cargo test
cargo run -- --page disk              # one page, filled for a picture; --list-pages has all
```

The switches are `--autoinstall RECIPE` and `--backend daemon|legacy`. `BOOTC_CUSTOM_RECIPE`,
`BOOTC_APP_ID`, `IGNORE_RAM` and `IGNORE_CPU` are the GTK frontend's.

| What | How |
|---|---|
| Welcome to Done through the deprecated command | `tests/e2e/run_rune.py`, on a build with `--features e2e` |
| The recipe of that, installed and booted in a VM | `.github/workflows/e2e-gnome-rune.yml` |
| The Flatpak of each port | `.github/workflows/flatpak-gnome-rune.yml` |

The Flatpak takes the icon theme from the host (`XDG_DATA_DIRS`). It is built without a network, from `gnome-rune/flatpak/cargo-sources.json`. Make that anew when
`Cargo.lock` changes, with
[flatpak-cargo-generator](https://github.com/flatpak/flatpak-builder-tools/tree/master/cargo),
and call the config in it `config.toml`:

```bash
python3 flatpak-cargo-generator.py Cargo.lock -o flatpak/cargo-sources.json
sed -i 's/"dest-filename": "config"$/"dest-filename": "config.toml"/' flatpak/cargo-sources.json
```

`flatpak/org.bootcinstaller.Installer.Devel.json` is generated: edit the other manifest, then run
`python3 flatpak/generate-devel.py` here. `data/` holds the desktop files, metainfo and polkit action;
what the shipped frontend also has is a copy, held to it by a test.

The layout follows [GNOME Setup](https://gitlab.gnome.org/Teams/STF/setup): a large picture
over the title, a round button at each side to go back and on, a check mark on the row that is
picked, and a tap on a disk that goes on. Under 700 px the buttons move to the header bar and
under the page. Under 600 px of height, a long list has no picture and its title is in the header bar.
The page order, the words and the icons are those of every frontend on Rune. There is no tour during the install
and no virtual disk.

Dead keys work. Nobody has tried an input method such as IBus, or Orca itself, on a desktop.
