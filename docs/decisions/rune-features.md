# Rune installers: which left-out features come back

Status: Accepted (decided for the maintainer on issue #775, 2026-12-30).

The Rune frontends and shared/wizard are in open PR #752, not on `dev`. They
leave out some things that a shipped frontend has. This page records what
happens to each one.

## Decisions

| Feature | Decision | Shipped frontends that have it | Reason |
|---|---|---|---|
| Slideshow or video during the install | **Bring back** the slideshow as still slides (title, text, optional image) from the branding file and the image catalog, with nothing product-specific in code. **Drop** video playback. | Slides of some form: all six, though not all show them during the install. Video: GNOME. | Slides carry what a product and an image want to say. Video would need a media stack in every desktop kit. |
| Credits | **Bring back** as a plain page or dialog of names and roles, read from the branding credits file and shown only when the file is set. No animated cards. | GNOME. | It credits people. |
| Virtual disk as the target | **Drop.** | GNOME, only when `BOOTC_VIRTUAL_DISK` is set. | It is a developer aid, not something a user of an installer needs. |
| Second disk for `/var` | **Bring back** with the current rules: not offered for composefs or ZFS targets, and with a keep-existing-data choice. | GNOME. | It protects a user's data and disk choice. Lifting the composefs refusal stays with #504. |
| Reuse of a local copy of the image | **Bring back** with the current safeguards: experimental, never the default, never on live media (the `sourceReuse` recipe field with `bootc_store_reuse`). | All six. | It is a choice about the install source that users have today. |
| Nested image list | **Drop** the tree and the breadcrumb rows. The shared wizard keeps one flat list with search. | GNOME (tree), KDE and COSMIC (breadcrumb rows). | A flat list with search is enough. Niri, XFCE and Pantheon already use one. |
| Password strength label | **Bring back** as one short advisory line in the shared wizard, for the password and the passphrase. It never blocks; the minimum length stays the only rule. | GNOME. | It helps a user choose, and it stops no install. |

The comparison in [`PARITY.md`](../PARITY.md#the-frontends-on-rune) found four
more. The maintainer decided on 2027-01-01 to drop all four:

| Feature | Decision | Shipped frontends that have it | Reason |
|---|---|---|---|
| Row `welcome_install` on the first page | **Drop.** | GNOME, Niri, XFCE, Pantheon. | The first page has one button, and a product names it with `welcome_button`. |
| Random line from `confirm_quotes` on the last question | **Drop.** | GNOME. | The page asks before a disk is erased. |
| Tour page text from `extensions.gnome` | **Drop.** | GNOME. | The slides say the same during the install. |
| `store_qr` artwork | **Drop.** | GNOME. | The store link is on the last page. |

The Bluefin example branding (`shared/branding/examples/bluefin/`) ships an
install video. That video will stop playing after the GNOME switch, and the
branding needs slides instead.

## What happens next

Each feature that comes back is built once, in shared/wizard, after #752
merges, so that all six Rune frontends get it. Each has its own issue, filed
with this ruling. A feature must land before the switch of each desktop that
had it.

The dropped items (video playback, the virtual disk, the nested image list and
the four of 2027-01-01) are accepted losses in the `features.json` comparison at each switch. The
shipped frontends keep them until their old code is removed.
