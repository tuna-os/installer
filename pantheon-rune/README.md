# Pantheon frontend on Rune

Draws the pages of [`shared/wizard`](../shared/wizard/README.md) with
[Rune](https://github.com/anomalyco/rune) and the `rune-pantheon` kit of
[rune-adwaita](https://github.com/hanthor/rune-adwaita): the stylesheet and the full-colour
icons of elementary, and Granite's header bar, dialogs and labels. What a page says and does is
in the wizard, not here. It isn't shipped: `frontends/pantheon/` is.

```bash
cd pantheon-rune
cargo test
cargo run -- --page disk              # one page, filled for a picture; --list-pages has all
```

A page with something to fill in has two sides, as in elementary's own installer: the picture
and the title, and what there is to do. The others are in the middle.

It needs elementary's icons and Inter on the system. Without the icons it draws the ones that
are built into the wizard.

## Flatpak

`flatpak/org.tunaos.InstallerPantheon.json`, built and pictured by
[`flatpak-gnome-rune.yml`](../.github/workflows/flatpak-gnome-rune.yml). It takes the place of
the shipped one: the same app id, command, desktop entry, metainfo and icon (`data/`), with
`fisherman` in `/app/bin`. It is not published. The switch
([#806](https://github.com/tuna-os/installer/issues/806)) points `shared/ci/frontends.json`
here, after the gates of [the decision](../docs/decisions/rune-frontends.md). It takes the
icon theme from the host (`XDG_DATA_DIRS`). The build has no network: make
`flatpak/cargo-sources.json` anew when `Cargo.lock` changes, as
[`gnome-rune`](../gnome-rune/README.md) says.
