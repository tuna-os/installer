# KDE frontend on Rune

Draws the pages of [`shared/wizard`](../shared/wizard/README.md) with
[Rune](https://github.com/anomalyco/rune) and the `rune-plasma` kit of
[rune-adwaita](https://github.com/hanthor/rune-adwaita): Breeze, Kirigami's form cards and
inline messages. What a page says and does is in the wizard, not here. It isn't shipped:
`frontends/kde/` is.

```bash
cd kde-rune
cargo test
cargo run -- --page disk              # one page, filled for a picture; --list-pages has all
```

It takes its icons from Breeze, light or dark. Without Breeze it draws the ones that are built in.

In a live session the keyboard page writes `kxkbrc` with `kwriteconfig6` and tells Plasma to
read it. KWin 6.4.5 applied the pick (run in Ubuntu 25.10 on 2026-12-31, with
`kwin_wayland --virtual`; not on a full Plasma desktop or a real keyboard). To check it again,
note that KWin serves its layout list only while there is more than one, so start with two:

```bash
busctl --user call org.kde.keyboard /Layouts org.kde.KeyboardLayouts getLayoutsList
```

## Flatpak

`kde-rune/flatpak/org.tunaos.InstallerKde.json`, built and pictured by
[`flatpak-gnome-rune.yml`](../.github/workflows/flatpak-gnome-rune.yml); not published. It is a
drop-in for the Flatpak of `frontends/kde/`: the same app id, command, desktop entry, metainfo
and icons (`data/`), with `fisherman` in it (gate 1 of
[`docs/decisions/rune-frontends.md`](../docs/decisions/rune-frontends.md)). It takes the icon
theme from the host (`XDG_DATA_DIRS`). The build has no network: make
`kde-rune/flatpak/cargo-sources.json` anew when `Cargo.lock` changes, as
[`gnome-rune`](../gnome-rune/README.md) says.

It follows Plasma's dark colour scheme through the desktop portal (checked on 2026-12-31 with
KWin and `xdg-desktop-portal-kde` 6.4).
