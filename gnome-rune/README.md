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

## Not here yet

- Unattended installs (`--autoinstall`).
- The windows that stop an install on a machine with too little memory, too few processors
  or no UEFI.
- The phone companion page. Its step is left out, with a line on stderr.
- The disk of `BOOTC_VIRTUAL_DISK`.
- The video during the install; Rune plays none. The picture and the store's code show
  instead.
- Fetching from the registry ahead of time after an install.
- The log is saved into a folder that the user picks, under a name of its own. Rune has no
  dialog for a file to save.

Nobody has tried it with a screen reader, with an input method or in a Flatpak, and it has
not installed a system.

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
