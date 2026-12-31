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
read it. Nobody has tried that on a running Plasma yet.
