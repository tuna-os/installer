# Review of the German Rune installer pictures (#779)

**An agent looked at these pictures on the maintainer's behalf. No person did,
and no native speaker has reviewed the German.**

- Run `53052944437`. The artifacts do not show its commit.
- The `pictures-de/` directory of each of the six `<desktop>-rune-pages`
  artifacts. These are preview pictures with made-up data, not pictures of a VM
  install.
- 222 pictures viewed, 37 per desktop, all 860x660. They were tiled side by side
  by page, at about 97% of their size.
- The screen-reader (`atspi`) dumps were only searched for one row (see below).
  They were not reviewed.

## Result

No German title, sentence, row detail or button word is clipped, overlapping or
ellipsized, and none of the wizard's own words is in English. The "…" after
"Example OS wird installiert" and "Warten auf Ihr Telefon" is part of the
message. Long texts wrap, for example the passphrase title on Pantheon
(`14-passphrase.png`). Nothing was changed.

| Desktop | Pictures viewed | German text cut or untranslated |
|---|---|---|
| GNOME | 37 | None |
| KDE | 37 | None |
| COSMIC | 37 | None |
| Niri | 37 | None |
| XFCE | 37 | None |
| Pantheon | 37 | None |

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
`15`, `21` and `31`.

One place shows no such sign: **GNOME `15-account.png`**. The "Automatisch
anmelden" row is wholly below the visible part of the page, and no fade can be
made out, apparently because only the gap between two cards is under it. The
row is on the page (the English screen-reader dump has "Sign in automatically"),
and the page scrolls. The English picture of the same run looks the same, so
this does not come from the translation and is not changed here.

## For a native speaker

Not cut, so not changed: on `30-failed-move.png`, "Starten Sie den Computer neu
und wieder davon" reads awkwardly.
