# Niri frontend on Rune

Draws the pages of [`shared/wizard`](../shared/wizard/README.md) with
[Rune](https://github.com/anomalyco/rune) and the `rune-dux` kit of
[rune-adwaita](https://github.com/hanthor/rune-adwaita): the look of Dank Material Shell. What a
page says and does is in the wizard, not here. It isn't shipped: `frontends/niri/` is.

```bash
cd niri-rune
cargo test
cargo run -- --page disk              # one page, filled for a picture; --list-pages has all
```

It draws in Google Sans Flex, or Inter where that is missing, and takes the symbolic icons of
Adwaita, then hicolor, then its own.

## Flatpak

`flatpak/org.tunaos.InstallerNiriRune.json`, built and pictured by
[`flatpak-gnome-rune.yml`](../.github/workflows/flatpak-gnome-rune.yml); not published. It takes the
icon theme from the host (`XDG_DATA_DIRS`). The build has no network: make
`flatpak/cargo-sources.json` anew when `Cargo.lock` changes, as
[`gnome-rune`](../gnome-rune/README.md) says.
