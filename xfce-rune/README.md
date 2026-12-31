# XFCE frontend on Rune

Draws the pages of [`shared/wizard`](../shared/wizard/README.md) with
[Rune](https://github.com/anomalyco/rune) and the `rune-xfce` kit of
[rune-adwaita](https://github.com/hanthor/rune-adwaita): Greybird, and the icons of
elementary-xfce. What a page says and does is in the wizard, not here. It isn't shipped:
`frontends/xfce/` is.

```bash
cd xfce-rune
cargo test
cargo run -- --page disk              # one page, filled for a picture; --list-pages has all
```

It looks for icons in elementary-xfce, then elementary, then hicolor, whatever theme the user
has set.

## Flatpak

`flatpak/org.tunaos.InstallerXfceRune.json`, built and pictured by
[`flatpak-gnome-rune.yml`](../.github/workflows/flatpak-gnome-rune.yml); not published. It takes the
icon theme from the host (`XDG_DATA_DIRS`). The build has no network: make
`flatpak/cargo-sources.json` anew when `Cargo.lock` changes, as
[`gnome-rune`](../gnome-rune/README.md) says.
