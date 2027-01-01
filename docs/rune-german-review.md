# Review of the German Rune installer pictures (#779)

**An agent looked at these pictures on the maintainer's behalf. No person did,
and no native speaker has reviewed the German.**

Two sets of pictures were looked at. Both are preview pictures with made-up data,
not pictures of a VM install.

1. **CI pictures, 222:** the `pictures-de/` directory of each of the six
   `<desktop>-rune-pages` artifacts of run `53052944437`, 37 per desktop, all
   860x660, tiled side by side by page at about 97% of their size. The artifacts
   do not show the run's commit, but it is from before #874 (`514d019d8`), which
   added the 38th page, `accessibility`, and its German texts.
2. **Local pictures,** from builds of the six frontends with #874, with
   `LANG=de_DE.UTF-8` (fonts and icons differ from CI's):
   - `38-accessibility.png` on all six (6 pictures), which completes the 38
     pages per desktop;
   - four other pages that #874 touches, `01`, `02`, `04` and `18` (24);
   - texts of #874 that no preview page shows, from a temporary change to the
     preview that is not committed: the details of the question before erasing
     (with an encrypted partition added), the errors for a disk that went away
     and for failed partitioning, and the two errors of the accessibility
     dialog (30, and more at a taller window to see below the scroll).

The screen-reader (`atspi`) dumps of the CI run were only searched for one row
(see below). They were not reviewed.

## Result

Two defects, both in the expanded details of the question before the install
("Jetzt auf dem Datenträger" came with #874). Both are fixed:

| Desktop | Defect | Fix |
|---|---|---|
| KDE | The value of "Jetzt auf dem Datenträger" was drawn over its name and past the dialog | `kde-rune` draws the row itself, and the value wraps |
| XFCE | The long name "Jetzt auf dem Datenträger" left too little room beside it for "ghcr.io/example/os:stable", and the end of that was cut off | The value may break inside a word |

The KDE one also happens in English. Local pictures at a
taller window show both rows whole after the fix. A test in each frontend fails
without it. No preview page opens these details, so CI's pictures will not show
them.

No other German title, sentence, row detail or button word that was pictured is
clipped, overlapping or ellipsized, and none of the wizard's own words is in
English. The "…" after "Example OS wird installiert" and "Warten auf Ihr
Telefon" is part of the message. Long texts wrap, for example the passphrase
title on Pantheon (`14-passphrase.png`).

| Desktop | Pages viewed | German defects found |
|---|---|---|
| GNOME | 38 | None cut (see below) |
| KDE | 38 | One, fixed |
| COSMIC | 38 | None |
| Niri | 38 | None |
| XFCE | 38 | One, fixed |
| Pantheon | 38 | None |

Not changed, because nothing is cut: on GNOME the name "Jetzt auf dem
Datenträger" wraps to one word per line, which is readable but tall. The GNOME
row is a widget of the kit.

## The accessibility dialog

Nothing is cut on any of the six. Only COSMIC and XFCE offer the dialog on the
first page; the preview draws it on the other four too. Only COSMIC has the
sizes of the display. "Größe der Anzeige", the name of that group, is visible in
no picture: COSMIC draws its explanation, "Wählen Sie, wie groß alles auf dem
Bildschirm ist.", and the percentages. The 200% row is below the scroll, and a
scroll bar shows it.

## English on the German pages

None of this is in the wizard's catalog:

- Image names and descriptions, the slideshow, the terms of use and the names
  and section headings of the credits. A distribution supplies these; here they
  are made up.
- Keyboard layout names (`03`) and time zone names (`04`). On a real computer
  they come from XKB and from the zone's ID.
- The install log, and the error line "No space left on device." (`29` to `31`).

## Content past the bottom of a page

Lists, pages and logs that do not fit scroll. A fade (GNOME), a scroll bar, or
both a cut row and a scroll bar show it on the pages concerned, such as `11`,
`15`, `21` and `31`. The expanded details of the question before the install
also scroll; KDE and XFCE show no scroll bar there, only a cut row.

One preview page shows no such sign: **GNOME `15-account.png`**. The "Automatisch
anmelden" row is wholly below the visible part of the page, and no fade can be
made out, apparently because only the gap between two cards is under it. The
row is on the page (the English screen-reader dump has "Sign in automatically"),
and the page scrolls. The English picture of the same run looks the same, so
this does not come from the translation and is not changed here.

## For a native speaker

Not cut, so not changed: on `30-failed-move.png`, "Starten Sie den Computer neu
und wieder davon" reads awkwardly.
