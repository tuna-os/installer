# COSMIC frontend on Rune

Draws the pages of [`shared/wizard`](../shared/wizard/README.md) with
[Rune](https://github.com/anomalyco/rune) and the `rune-libcosmic` kit of
[rune-adwaita](https://github.com/hanthor/rune-adwaita): the colours, cards and round buttons
of libcosmic, and the icons of COSMIC. What a page says and does is in the wizard, not here. It
isn't shipped: `frontends/cosmic/` is.

```bash
cd cosmic-rune
cargo test
cargo run -- --page disk              # one page, filled for a picture; --list-pages has all
```

The header bar has the window's buttons, and the strip below it names the parts of the install.
It is dark or light as the desktop is; COSMIC is dark unless the user changes that. For pictures
of the dark one, run `capture.sh` with `THEME=dark`.

Icons come from the theme `Cosmic` (`cosmic-icons`), whatever theme the user has set. The
wizard's built-in ones stand in for those that it hasn't.

## Flatpak

`flatpak/org.tunaos.InstallerCosmic.json`, built and pictured by
[`flatpak-gnome-rune.yml`](../.github/workflows/flatpak-gnome-rune.yml). It takes the place of
the shipped one: the same app id, command, desktop entry, metainfo and icon (`data/`), with
`fisherman` in `/app/bin`. It is not published. The switch points `shared/ci/frontends.json`
here, after KDE's and the gates of [the decision](../docs/decisions/rune-frontends.md). It takes the
icon theme from the host (`XDG_DATA_DIRS`). The build has no network: make
`flatpak/cargo-sources.json` anew when `Cargo.lock` changes, as
[`gnome-rune`](../gnome-rune/README.md) says.
