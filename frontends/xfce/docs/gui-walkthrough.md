# Installing TunaOS with the XFCE installer — a walkthrough

This is what the installer looks like, screen by screen. Every image on this
page is generated in CI from the real GTK3 wizard by
`tests/gui/capture-screens.py`, so it cannot drift from the app the way
hand-taken screenshots do.

The capture runs headless under Xvfb against fixtures — a canned image catalog
and the shared `fisherman probe --json` fixture (`shared/probe/fixtures/laptop.json`)
— so it never touches a real disk and the output is reproducible.

The capture shows every page. A real install skips a page that has nothing
to say, so you do not see all of them. Each section below says when its page
shows. The page order is `PAGE_ORDER` in `tuna_installer_xfce/pages.py`.

---

## 1. Welcome

![Welcome](screenshots/01-welcome.png)

Nothing is written to any disk until you confirm on the final step. The dotted
line across the top is the progress indicator for the whole wizard. There is
no Back button here: there is nothing to go back to.

## 2. Language

![Language](screenshots/02-language.png)

The language of the new system. The search box filters the list. The list
opens on the language of this session. If that language is not in the list,
the first row is "Keep the image's setting".

## 3. Keyboard layout

![Keyboard layout](screenshots/03-keyboard.png)

The keyboard layout of the new system. The layout also changes for this
session at once. Type in the test field to try it.

## 4. Time zone

![Time zone](screenshots/04-timezone.png)

The time zone of the new system. The installer does not detect it: pick the
closest city.

## 5. Network

![Network](screenshots/05-network.png)

This page shows only when the install must download the image. An install
from live media, or of an image that is already on the computer, does not
download. Next waits until the network check passes. **Network settings**
opens the network tool, and **Recheck** checks again.

## 6. Disclaimer

![Disclaimer](screenshots/06-prerelease.png)

This page shows only when `RELEASE_TYPE` in `os-release` is `pre-release` or
`experiment`. When `os-release` sets `EXPERIMENT`, the page shows that text.

## 7. Terms of use

![Terms of use](screenshots/07-eula.png)

This page shows only when the image ships terms of use
(`/usr/share/tuna-installer/eula.xml`). Next waits until you tick "I have read
and accept the Terms of Use". If the file cannot be read, the page has no
tick box, and **Power off** is the only way out. The capture shows that case.

## 8. What to install

![Source](screenshots/08-source.png)

Each row is a bootc image. The label gives the product and the channel, and
the search box filters the list. The page selects the branding
`default_image`, then the catalog `default_image`. If the catalog has
neither, no row is selected and Next waits. On live media with the daemon
backend, this page does not show: the daemon installs the image of the media.

## 9. Intel RST

![Intel RST](screenshots/09-rst.png)

This page shows only when the computer uses Intel RST (RAID mode). RST can
hide disks from Linux. If the disk that you want is not on the next page,
switch the storage to AHCI in the firmware settings. **Power off** is on the
page for that.

## 10. Where to install it

![Destination](screenshots/10-destination.png)

The disks come from fisherman's probe, in fisherman's order
(`shared/probe/README.md`). With the daemon backend, a disk that is too small
shows dimmed, with the size it needs. The installation medium, loop devices
and DVD drives are not in the list.

You can pick a disk that has too little free space, or a partition table that
does not allow another system. The page then says why the installation erases
the disk. The next page is skipped, and the confirm page asks once more: its
**Erase everything** button unlocks after three seconds.

## 11. Existing data

![Existing data](screenshots/11-wipe.png)

This page shows only with the daemon backend, when the disk has data on it
and enough free space for the install. **Install to Free Space** keeps the
data. **Use Entire Disk** erases the disk.

## 12. Disk encryption

![Setup](screenshots/12-setup.png)

The passphrase fields stay disabled until you choose an option that needs one.
Filesystem and btrfs subvolume layout live under **Advanced**, because the
default is right for nearly everyone.

## 13. Your account

![Identity](screenshots/13-identity.png)

The computer name becomes the hostname. Its first value comes from the image.
The account is an administrator on the new system. Type the password two
times: Next waits until the two match. The eye icon shows what you typed.

## 14. Confirm

![Confirm](screenshots/14-confirm.png)

The last screen before anything is written, and the only one whose button is
styled as destructive. The summary lists the target disk, filesystem,
encryption, hostname and image, the account when the image needs one, and
the language, keyboard layout and time zone. The `confirm_warning` line names
the disk that will be erased. Everything above this point is reversible by
quitting.

## 15. Installing

![Progress](screenshots/15-progress.png)

The log is visible by default — XFCE users want the output. The step label and
progress bar are driven by fisherman's JSON progress protocol
(`shared/progress/README.md`) rather than a timer, so the bar reflects real
progress rather than an estimate. The Back/Next bar is gone: an install
cannot be backed out of. **Cancel** stops the install, and asks first.

## 16. Recovery key

![Recovery key](screenshots/16-recovery.png)

This page shows only after an encrypted install. It shows the recovery key,
with **Copy to clipboard** and a QR code button. **Done** stays insensitive
until you tick the box that says you saved the key. The capture has no TPM
install, so this frame has no key. Frame 19 shows the page with a key.

## 17. Handoff

![Handoff](screenshots/17-handoff.png)

The system is installed. The text says what **Continue** does: restart the
computer into the new system, restart only userspace, or keep the live
session as the installed system. With the daemon backend, the daemon's probe
decides. Otherwise, **Continue** restarts the computer. **Not now** goes to
the done page without a restart.

## 18. Done

![Done](screenshots/18-done.png)

"<product> is installed" (`done_title`), then remove the installation medium
and restart (`done_subtitle`). The page has its own **Close**, **Not now**
and **Restart now** buttons in place of Back/Next.

## 19. Recovery key, after a TPM install

![Recovery key with a key](screenshots/19-recovery.png)

The recovery key page again, with a key. The capture sends a recovery-key
event through the same parser that a real install uses. The frame fails if
the key is not on the screen, or if **Done** is live before the tick.

## 20. Cancelled

![Cancelled](screenshots/20-cancelled.png)

A confirmed Cancel, or fisherman exit code 130, shows this page
(`done_cancelled_title`). It is not the failure page. It shows the path of
the install log and offers **View install log**, **Try again** and **Close**.
It does not offer a restart.

---

## Regenerating these

```sh
sudo apt-get install -y python3-gi python3-gi-cairo gir1.2-gtk-3.0 xvfb imagemagick
xvfb-run -a python3 tests/gui/capture-screens.py docs/screenshots
```

The script reads its own output back and fails if a screen did not really
render — too few distinct colours, a near-uniform flat fill, or no text. That
check exists because a capture rig which only asserts its PNGs *exist* will
happily publish blank pages: the files are present and non-empty, and the
pages are empty.

It also waits for GTK to actually paint each page before grabbing it. GTK3
paints from its frame clock, on a timed source, so "no events pending" does
not mean "drawn": the harness used to stop there, and CI committed the source
page as the destination frame, the identity page as the confirm frame and the
progress page as the done frame, while the widget-tree text still credited
every screen. The grab now waits for two `after-paint` frames and an X sync,
theme animations are off, and a frame that is pixel-identical to the one
before it, a stack showing the wrong page, Back in the wrong place, a confirm
summary missing a row or the erase warning, or a done page without its title,
Close and Restart now all fail the job.
