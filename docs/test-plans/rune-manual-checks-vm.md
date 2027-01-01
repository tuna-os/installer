# A short try of the Rune installer, by a person

About 15 minutes, once, on GNOME, for
[#780](https://github.com/tuna-os/installer/issues/780). CI does the
[other checks](rune-manual-checks.md) on all six desktops. It can't say whether the
voice can be followed, or whether a real phone likes the code.

One command opens a window with a real TunaOS desktop, its new installer and Orca.
Nothing in it can touch your computer's disk: the installer talks to a made-up
backend, and the machine forgets everything when you close it.

## Before you start

You need a Linux computer with an Intel or AMD processor, about 30 GB free, and
speakers or headphones. For the phone, both must be on the same Wi-Fi or network.
[`tests/rune-vm/README.md`](../../tests/rune-vm/README.md) says which programs to
install.

In a clone of this repository, on `dev`:

```bash
git pull
tests/rune-vm/vm.py gnome
```

The first time takes a while: it downloads the desktop and builds the installer.
After that, it opens in about a minute. `xfce`, `niri`, `kde`, `cosmic` and `pantheon`
open the other desktops, if you want to look at one.

You are logged in as `tester`; the password is `tester` too. Press **Ctrl+Alt+G**
to give the machine your whole keyboard, and again to take it back. Without that,
your own desktop keeps keys such as Super.

GNOME opens with its overview: press Escape to get the desktop.

The runs are in the app menu, named "Try 1", "Try 2" and so on. You can also open
a terminal in the machine and type the command in the table.

| In the menu | Command | For |
|---|---|---|
| Try 1 rehearsal | `try rehearsal` | The whole installer, to the last page |
| Try 2 every page | `try pages` | One page after the other. Close a window to get the next |
| Try 3 typing and phone | `try typing` | Typing that is checked, and the phone form |
| Try 4 accessibility button | `try access` | COSMIC and XFCE only |
| | `try orca` | Starts the screen reader. The same again stops it |
| | `try about` | What to copy into a report |

## The steps

### 1. Orca, with your eyes closed (10 minutes)

1. In a terminal in the machine, type `try orca`. You should hear a voice.
2. Start **Try 1 rehearsal** and close your eyes. On each page, do you know where
   you are and what you can do?
3. Type a password. Orca must **not** say the letters.
4. Listen during the install. Does it tell you how far it is, without talking all
   the time?

### 2. A real phone (5 minutes)

1. Start **Try 3 typing and phone**, go on to the account page and press the phone
   button.
2. Scan the code. The phone warns about the certificate. That is expected: go on.
3. Send the form. Does the computer now show what you sent?

If the phone finds nothing, the firewall of your own computer may block port 8443.

## When you find something

Type `try about` in the machine and copy the text. Then
[open an issue](https://github.com/tuna-os/installer/issues/new) for each problem,
with the form at the end of [the test plan](rune-manual-checks.md#filing-a-problem).
Or put rough notes for everything in one comment on
[#780](https://github.com/tuna-os/installer/issues/780), such as "the disk page
says only 'button'"; an agent can make the issues from that.

Then tick the two boxes in [the results](rune-manual-checks.md#results).

## What the machine can't show

- Its graphics and sound go through your computer. A flicker or a crackle may be the
  machine's, so say that you saw it here.
- It is an installed desktop, not the live medium, and no real install runs.
- The installer is built from `dev`. The one that tunaOS ships may be older.
