# XFCE frontend on Rune

Draws the pages of [`shared/wizard`](../shared/wizard/README.md) with
[Rune](https://github.com/anomalyco/rune) and
[rune-xfce](https://github.com/hanthor/rune-xfce): Greybird, and the icons of
elementary-xfce. What a page says and does is in the wizard, not here. It isn't shipped:
`frontends/xfce/` is.

```bash
cd xfce-rune
cargo test
cargo run -- --page disk              # one page, filled for a picture; --list-pages has all
```

It looks for icons in elementary-xfce, then elementary, then hicolor, whatever theme the user
has set. It draws dark when Xfce's GTK theme is a `-dark` one, with more contrast when it is
`HighContrast`, and both for `HighContrastInverse`. The toolkit can't see this by itself: the
installer reads `xsettings.xml`, and again each second, so an open window follows a change. On X11
it takes Xfce's window scaling (200 %) from there too, with the DPI, unless
`WINIT_X11_SCALE_FACTOR` is set. It reads those at the start only.

## Flatpak

`flatpak/org.tunaos.InstallerXfce.json`, built and pictured by
[`flatpak-gnome-rune.yml`](../.github/workflows/flatpak-gnome-rune.yml). It takes the place of
the shipped one: the same app id, command, desktop entry, metainfo and icon (`data/`), with
`fisherman` in `/app/bin`. It is not published. The switch
([#802](https://github.com/tuna-os/installer/issues/802)) points `shared/ci/frontends.json`
here, after the gates of [the decision](../docs/decisions/rune-frontends.md). It takes the
icon theme from the host (`XDG_DATA_DIRS`). The build has no network: make
`flatpak/cargo-sources.json` anew when `Cargo.lock` changes, as
[`gnome-rune`](../gnome-rune/README.md) says.
