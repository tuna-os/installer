# Review of the Rune installer page pictures (#777)

**An agent looked at these pictures on the maintainer's behalf. No person did.**

- Run `52783830644`, commit `ab52b7ffc` (the head of #798).
- These are the `--page` preview pictures with made-up data. They were not
  taken during the VM install.
- 210 pictures viewed, 35 per desktop, all 860x660. They were viewed at full
  size, tiled side by side by page.
- The screen-reader (`atspi`) dumps were not reviewed in full. They were only
  searched to see whether text missing from a picture was on the page.

No page is blank, and the titles, sentences and button words match across the
six desktops. Differences in icons, layout and button order that follow the
desktop's own style are not listed.

## Not done by this review

This record does not complete #777. Still left for it:

- A person's look at the pictures.
- A passing VM install (`E2E (install <name>-rune)`) for each of the six
  desktops on the code that merges. These pictures say nothing about that.

## Fixed

**F1. Buttons that only look or try again had the restart icon.** "Recheck"
(`08-network.png`), "Look again" (`10-no-disk.png`) and "Try again"
(`28-failed.png`, `30-failed-log.png`, `31-cancelled.png`) used the same icon
as "Restart now". On GNOME and Niri that is a power symbol with an arrow, so on
`10-no-disk.png` "Look again" and "Power off" looked almost the same. They now
have a refresh icon of their own (`shared/wizard/src/icon.rs`). The pictures
above are from before the fix.

The fix is in the shared pages, so it applies to all six desktops. The table
below lists F1 only where the old icon looked like the power symbol: KDE and
COSMIC drew it as a circular arrow, and XFCE and Pantheon show no icon on
these buttons.

## Open

**O1. Japanese is drawn as empty boxes.** `02-language.png` on KDE, XFCE and
Pantheon shows boxes for `日本語 (日本)`. On GNOME, COSMIC and Niri that row is
below the visible part of the list, so those pictures say nothing about it. The
likely cause is the capture runner: `cargo-test-gnome-rune.yml` installs only
`fonts-inter` and `fonts-dejavu-core`. It has not been checked on a live medium
or in a Flatpak. To do: add a CJK font to the capture job and look again.

**O2. The chosen time zone is out of view.** `04-timezone.png` on GNOME and
COSMIC does not show the preselected `London (Europe)`. The list starts at the
top and nothing on screen says what is chosen. The other desktops show it only
because this short list fits far enough. A real list of time zones is much
longer. To do: scroll a list to its current row when the page opens.

**O3. GNOME cuts content off above the buttons.** Rows are cut through the
middle, with no scrollbar or fade in the picture:

- `16-confirm.png`: Keyboard and Time zone are not visible.
- `17-confirm-erase.png` and `18-erase.png`: Language, Keyboard and Time zone
  are not visible (18 also has the dialog over the list).
- `02-language.png`, `03-keyboard.png`, `04-timezone.png`: the list is cut.
- `30-failed-log.png`: the log is cut through a line.

The review page matters most: it asks the person to check choices that they
may not know are there.

**O4. Two different smallest disk sizes.** `10-no-disk.png` asks for "at least
50 GiB" on all six, while `09-disk.png` and `35-rst.png` say "needs at least
20 GiB". 20 GiB is the preview's daemon data (`preview.rs`); 50 GiB is fixed in
`words.rs` and `disks.rs`. To check: with a daemon whose minimum is not 50 GiB,
the "No disk found" sentence should not name 50.

**O5. COSMIC's welcome page shows the download icon.** `01-welcome.png` on
COSMIC has an arrow into a tray, the same as its install page, where the others
show a computer. The built-in drawings of `Icon::Welcome` and `Icon::Install`
are the same, and COSMIC appears to fall back to it.

**O6. XFCE shows a faint "36%" over the progress bar.** `19-install.png`,
`20-install-log.png` and `21-cannot-stop.png`. It is hard to read, and it sits
under "5 of 8", which reads as a different amount. No other desktop shows it.

## By desktop

| Desktop | Pictures viewed | Result: defects by page |
|---|---|---|
| GNOME | 35 | F1: `08`, `10`, `28`, `30`, `31`. O2: `04`. O3: `02`, `03`, `04`, `16`, `17`, `18`, `30`. O4: `10` against `09`, `35`. |
| KDE | 35 | O1: `02-language.png`. O4: `10` against `09`, `35`. |
| COSMIC | 35 | O2: `04-timezone.png`. O4: `10` against `09`, `35`. O5: `01-welcome.png`. |
| Niri | 35 | F1: `08`, `10`, `28`, `30`, `31`. O4: `10` against `09`, `35`. |
| XFCE | 35 | O1: `02-language.png`. O4: `10` against `09`, `35`. O6: `19`, `20`, `21`. |
| Pantheon | 35 | O1: `02-language.png`. O4: `10` against `09`, `35`. |

Pages with no number above had no defect found.
