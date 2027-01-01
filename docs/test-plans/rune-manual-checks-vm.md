# Trying the Rune installers in a virtual machine

Simple steps for the [manual checks](rune-manual-checks.md) of
[#780](https://github.com/tuna-os/installer/issues/780). One command opens a
window with a real TunaOS desktop, its new installer, Orca and Japanese input.
Nothing in it can touch your computer's disk: the installer talks to a made-up
backend, and the machine forgets everything when you close it.

Plan about 45 minutes for each desktop, plus the first build. You don't have to
do them in one go. **Start with XFCE**: its switch is the first.

## Before you start

You need a Linux computer with an Intel or AMD processor, about 30 GB free, and
speakers or headphones. For the phone, both must be on the same Wi-Fi or network.
[`tests/rune-vm/README.md`](../../tests/rune-vm/README.md) says which programs to
install.

In a clone of this repository, on `dev`:

```bash
git pull
tests/rune-vm/vm.py xfce
```

The first time takes a while: it downloads the desktop and builds the installer.
After that, it opens in about a minute. The other names are `niri`, `kde`, `cosmic`,
`pantheon` and `gnome`, in the order in which they switch.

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

## The steps, the same on each desktop

Write down what is wrong as you go. Don't stop to find out why.

### A. Look (10 minutes)

1. Start **Try 1 rehearsal**. Is the whole window on the screen?
2. Make the window small, then large. Is anything cut off or on top of something else?
3. In the desktop's settings, change the scale to 125 %, then 200 %. Then try dark,
   and high contrast where the desktop has it. Is everything sharp and readable?
4. Start **Try 2 every page** and look at each page once.

### B. Keyboard only (10 minutes)

1. Start **Try 1 rehearsal**, then push the mouse away.
2. Go to the last page with Tab, Shift+Tab, the arrows, Space, Enter and Escape.
   Can you always see where you are? Can you reach everything?
3. At the question before the install, press Enter at once. It must go **back**,
   not install.
4. In a terminal, type `try rehearsal no-tpm` and do it again. This one asks for a
   passphrase and shows a recovery key. `try rehearsal existing-data` has a disk
   that is in use.

### C. Orca, with your eyes closed (15 minutes)

1. In a terminal, type `try orca`. You should hear a voice.
2. Start **Try 1 rehearsal** and close your eyes. On each page, do you know where
   you are and what you can do? Is each button, switch and field named?
3. Type a password. Orca must **not** say the letters.
4. Listen during the install. Does it tell you how far it is, without talking all
   the time?
5. Start **Try 2 every page** and listen to the pages that the rehearsal skipped.

### D. Japanese (5 minutes)

1. Start **Try 3 typing and phone** and go on to the account page.
2. Click **Full name** and turn Japanese on: **Super+Space** on GNOME,
   **Ctrl+Space** on KDE, COSMIC, Niri and XFCE. On Pantheon, try both.
3. Type `nihongo`. にほんご shows in the field. Press Space for 日本語, then Enter.
   It must be there **once**, and you must still be on the same page.
4. Type `sakura`, then press Escape until it is gone. 日本語 must stay.
5. Do the same in **Username**. The installer must say that the name isn't allowed.
6. Go to the password field and type. No list of Japanese words may show up.

### E. A real phone (5 minutes)

1. In the same run, press the phone button on the account page.
2. Scan the code. The phone warns about the certificate. That is expected: go on.
3. Send a password that is too short, then two that differ. Does it say what is wrong?
4. Send a good one. Does the computer now show what you sent?
5. Open the same link again. It must be refused.

If the phone finds nothing, the firewall of your own computer may block port 8443.

### F. The accessibility button (5 minutes, COSMIC and XFCE)

It is new, and nobody has tried it in a real session.

1. Orca must be off. Start **Try 4 accessibility button** and press
   **Accessibility** on the first page.
2. Turn **Screen reader** on. Do you hear a voice? Does it read this page?
3. Turn it off. Does it stop? Close the installer, start it again and look whether
   the switch is right.
4. On COSMIC, pick each **Size of the display**. Does the whole screen change? Can
   you still reach every button at 200 %? Does 100 % bring it back?

## When you find something

Type `try about` in the machine and copy the text. Then
[open an issue](https://github.com/tuna-os/installer/issues/new) for each problem,
with the form at the end of [the test plan](rune-manual-checks.md#filing-a-problem).
Or put rough notes for everything in one comment on
[#780](https://github.com/tuna-os/installer/issues/780), such as "KDE, C2: the disk
page says only 'button'"; an agent can make the issues from that.

Then tick the boxes in [the results](rune-manual-checks.md#results): A is line 1,
C is 2, B is 3, D is 4, E is 5 and F is 6. Only a person who did the step ticks a box.

## What the machine can't show

- Its graphics and sound go through your computer. A flicker or a crackle may be the
  machine's, so say that you saw it here.
- It is an installed desktop, not the live medium, and no real install runs.
- The installer is built from `dev`. The one that tunaOS ships may be older.
