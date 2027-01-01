# How the Rune frontends replace the shipped ones

- Status: Accepted (decided for the maintainer on issue #782, 2026-12-30). No
  desktop switches until it passes its gates. Merging this record changes no
  code, workflow or manifest.
- Date: 2026-12-30
- Changed: 2026-12-31. The first answer to question 1 is replaced: the
  installer medium uses the Rune frontends, not gnome-setup.
- Changed: 2026-12-31. The older frontends get no more work, and the medium
  switches all six desktops at once. See
  [No more work on the older frontends](#no-more-work-on-the-older-frontends).
- Issue: [#782](https://github.com/tuna-os/installer/issues/782)
- Related: [#774](https://github.com/tuna-os/installer/issues/774),
  [#443](https://github.com/tuna-os/installer/issues/443),
  [which left-out features come back](rune-features.md),
  [tunaOS#4905](https://github.com/tuna-os/tunaOS/issues/4905) and its
  [ADR 0018](https://github.com/tuna-os/tunaOS/blob/main/docs/adr/0018-image-installer-suite-and-fisherman-retirement.md)

## No more work on the older frontends

**The maintainer decided, on 2026-12-31:** stop improving the old installers
and move to the new one. It is built on Rune, and its default flow is the one
of GNOME Setup.

The older frontends are `bootc_installer/` with `data/` and `flatpak/`, and
everything under `frontends/`. How we apply the decision (Claude's reading,
which the maintainer can change):

- They get a change only for a defect that blocks an install, loses data or is
  a security problem, and only while a live ISO still ships them. Dependency
  updates count as that. Features, looks, tests, translations and refactors go
  to `shared/wizard/` and `<name>-rune/`, or nowhere.
- This starts now, not at the switch of each desktop. It replaces "fixes only"
  in section 2 and "during that time" in section 4.
- **The installer medium** does not follow the order in section 3. It switches
  KDE, COSMIC, Niri, XFCE and Pantheon together, after GNOME
  ([tunaOS#6645](https://github.com/tuna-os/tunaOS/pull/6645)). They build from
  one pin, and each cell has its own test install.
- **The live ISOs and the published Flatpaks** keep the order and the gates of
  section 3, because users outside tunaOS get those too.

## Context

This section describes 2026-12-30, before the change above.

The Rune frontends (`<name>-rune/`, with all pages and words in
the shared/wizard folder) are in
[PR #752](https://github.com/tuna-os/installer/pull/752). On 2026-12-30 it was
open, so they were not on `dev` and no user had one. Two sets of six frontends
cost more to maintain than one set.

There are two install paths:

- **The current path.** The live ISO, fisherman and the six shipped frontends
  in this repository. It is the default.
- **The new medium (ADR 0018).** GNOME and Pantheon use upstream gnome-setup.
  KDE, COSMIC, Niri and XFCE keep native frontends, which become full ports.
  [tunaOS#4905](https://github.com/tuna-os/tunaOS/issues/4905) also lists Tuna
  for gnome-setup. The ADR rejected gnome-setup on every desktop, because each
  desktop must keep its native look. When the medium meets its exit criteria,
  the medium becomes the default. The current path stays as a fallback for two
  `:stable` promotions. Only then does the ADR retire it, with the GNOME
  frontend of this repository, and move the native frontends to another
  repository.

What the live ISOs ship today:

- The tunaOS ISOs for KDE, COSMIC, Niri and XFCE each ship the frontend of
  their desktop.
- The tunaOS ISOs for GNOME **and Pantheon**, and the Bluefin/Dakota ISO
  ([projectbluefin/dakota-iso](https://github.com/projectbluefin/dakota-iso)),
  ship the GNOME frontend. No tunaOS ISO ships `frontends/pantheon/`.

What differs today between the two sets:

- A Rune frontend draws with a kit that copies the look of the desktop. It is
  not the toolkit of the desktop.
- Each Rune frontend lacks some features of the shipped ones.
  [`rune-features.md`](rune-features.md) (Accepted) says which come back and
  which are accepted losses.
- Most new text is English only
  ([#779](https://github.com/tuna-os/installer/issues/779)).
- No Rune frontend has installed through a real `fishermand`
  ([#778](https://github.com/tuna-os/installer/issues/778)). Only the GNOME one
  has a Flatpak and a VM install test
  ([#776](https://github.com/tuna-os/installer/issues/776),
  [#777](https://github.com/tuna-os/installer/issues/777)).
- The kits come from a personal repository, at a commit on a feature branch
  ([#781](https://github.com/tuna-os/installer/issues/781)).

## 1. Do the Rune frontends replace gnome-setup on the medium?

**Decision: the Rune frontends replace gnome-setup on the medium too**, for
GNOME and Pantheon, as well as the frontends in this repository.

- **The maintainer decided, on 2026-12-31:** tunaOS GNOME gets our own
  installer on Rune, which drives `fishermand`. It is modelled on gnome-setup,
  with improvements. The maintainer also asked that the other frontends follow
  on Rune, with as much shared code as possible, while each still feels native
  to its desktop.
- **Pantheon media** move to Rune too. Claude proposed this; the maintainer has
  not ruled on it.
- **Tuna Desktop** stays on gnome-setup; this record does not cover it.

The first decision (2026-12-30) kept gnome-setup on the medium. The amendment
to [ADR 0018](https://github.com/tuna-os/tunaOS/blob/main/docs/adr/0018-image-installer-suite-and-fisherman-retirement.md)
records the change there.

On the medium, "native frontend" in ADR 0018 means the Rune frontend with the
kit of that desktop, not the real toolkit of the desktop.

## 2. Is #443 still wanted?

| Option | Result |
|---|---|
| A. The KDE Rune frontend takes its place | Close #443 as superseded. Its test (the KDE cell passes all seven stages) moves to the KDE switch. |
| B. Finish #443 and drop `kde-rune/` | KDE keeps Qt 6 and Kirigami, and stays a separate copy of the pages. |
| C. Finish #443, then switch later | Work goes into code that we plan to delete. |

**Decision: A.** The KDE Rune frontend takes the place of #443. #443 is
superseded and should be closed as such. Its test (the KDE cell passes all
seven stages) moves to the KDE switch. The comments on #443 say that the
screens of the port are merged, and `frontends/kde/` already declares the
daemon backend. What stays open is mostly tests and the executor, which the
switch needs too. Until the switch, `frontends/kde/` gets fixes only. It stays
shipped.

## 3. The order of the desktops, and what each must pass

| Option | Order | Reason for and against |
|---|---|---|
| A. Native desktops of the ADR first | XFCE, Niri, KDE, COSMIC, Pantheon, GNOME | These four stay after the ADR. GNOME, the reference for the others and the one on the Bluefin media, goes last. |
| B. GNOME first | GNOME, then the others | Only GNOME has a Rune Flatpak and VM test now. But it is the frontend that the ADR retires. |
| C. All six at once | one switch | Shortest time with two sets. One defect stops every desktop. |

**Decision: A.** The order is XFCE, Niri, KDE, COSMIC, Pantheon, GNOME, and
each desktop must pass all the gates below. XFCE and Niri go first to prove
the switch on two desktops. COSMIC comes after KDE because #752 already moves
its contract code to the shared/rust folder, so two copies cost less there.
The switches run one at a time, in this order.

The new medium uses the Rune frontends, so GNOME and Pantheon switch even if
the medium meets its exit criteria first. A shipped frontend goes only when no
live ISO still ships it. For GNOME that means the tunaOS GNOME and Pantheon ISOs
and the Bluefin/Dakota ISO.

Before the first switch:

- #752 is merged, and the kit pin is on a default branch (#781).
- The walks against `fishermand` run in CI, and one real install boots (#778).

Each desktop must then pass all of these:

1. A Flatpak that is a drop-in for the shipped one (#776). It keeps:
   - the app ID, and for GNOME the `.Devel` app ID too;
   - the launch command (Dakota runs `--command=bootc-installer`);
   - `fisherman` in `files/bin/`, which the live ISOs link to
     `/usr/local/bin/fisherman`;
   - what it reads on a live ISO: `recipe.json` (also through
     `BOOTC_CUSTOM_RECIPE`), `images.json`, `live-iso-mode`, `branding.json`,
     `locale` and `autoinstall.json` in `/etc/bootc-installer/`, as far as the
     shipped one reads them (`docs/live-iso.md`);
   - the `tuna-installer-ready` stamp, where the shipped one writes it;
   - the names under which it is published, which the live ISOs fetch.
2. Its job in `e2e.yml` drives the Rune frontend, installs in a VM and boots (#777).
3. The features that [`rune-features.md`](rune-features.md) brings back, and
   that the shipped frontend of this desktop has, are in the shared/wizard
   folder. The screen contract (`docs/walkthrough/`), the branding copy keys
   and `features.json` show no loss that it did not accept.
   [`PARITY.md`](../PARITY.md#the-frontends-on-rune) has the comparison for all
   six, held by tests, and lists what is left out, with the decision.
4. No language of the shipped frontend is lost (#779).
5. CI did the checks of #780 in a real session of the desktop
   (`tests/rune-vm/`): the keyboard only, Orca, an input method, and the phone
   page where there is one. Once, for all six, a person heard Orca and used a real
   phone on GNOME. The maintainer decided this on 2027-01-01; before, a person had
   to do all of it on each desktop.
6. On the new medium, for KDE, COSMIC, Niri and XFCE: its cell passes what the
   shipped frontend passes there.
7. Each live ISO that ships the old frontend, built with the Rune Flatpak,
   boots and installs. For GNOME these are the three ISOs named in "Context".
   For Pantheon there is none.

## 4. When the old code goes away

| Option | Result |
|---|---|
| A. In the switch PR | No time with two sets. Going back means a revert of a large PR. |
| B. Per desktop, after two releases with the Rune frontend | Going back is a small change to what is published. |
| C. After the last switch | Two sets stay until the end. |

**Decision: B.** The old code of a desktop is removed after two releases with
its Rune frontend. It follows the two `:stable` promotions of the ADR. "Two
releases" means two runs of `release.yml` from `prod` with no open defect that
blocks an install. During that time the old code gets no new features. The
live ISOs pin the build that they ship, so the old code also stays until no
live ISO pins a build of it. The removal PR deletes the old tree, its
workflows and its tests. `shared/python/` goes when GNOME, XFCE and Pantheon
are all gone.

## Switch issues

The switch issues are filed with this ruling, one in tuna-os/installer for
each desktop, in this order, and linked from
[#782](https://github.com/tuna-os/installer/issues/782).

Each body below ends with the same text:

> Gate: all items in "3. The order of the desktops" of
> `docs/decisions/rune-frontends.md`.
> Order: "Blocked by the X switch" means until a release has published the Rune
> frontend of X, not until that issue closes. A skipped desktop blocks nothing.
> Switch: publish the Rune Flatpak in place of the shipped one, under the same
> names (`ghcr.io/tuna-os/bootc-installer:<frontend>`,
> `shared/ci/frontends.json`; for GNOME also the `latest` tags and the
> `.flatpak` release files). Then move the pins of the live ISOs to it.
> Done when: two releases shipped it with no open defect that blocks an
> install, no live ISO pins an old build, and a PR removed the old code.

| Desktop | Title | Body, before the common text |
|---|---|---|
| XFCE | Switch XFCE to the Rune frontend | `xfce-rune/` replaces `frontends/xfce/`. First switch. Blocked by #752, #778, #781, #785 (slides) and #788 (local image copy). |
| Niri | Switch Niri to the Rune frontend | `niri-rune/` replaces `frontends/niri/`. Blocked by the XFCE switch. |
| KDE | Switch KDE to the Rune frontend | `kde-rune/` replaces `frontends/kde/`. Blocked by the Niri switch. Takes the place of #443: the KDE cell passes all seven stages. Try the keyboard page on a running Plasma. |
| COSMIC | Switch COSMIC to the Rune frontend | `cosmic-rune/` replaces `frontends/cosmic/`. Blocked by the KDE switch. Keep the shared/rust folder. |
| Pantheon | Switch Pantheon to the Rune frontend | `pantheon-rune/` replaces `frontends/pantheon/`. Blocked by the COSMIC switch. The tunaOS Pantheon ISO ships the GNOME frontend, so the GNOME switch changes that ISO, not this one. The new medium uses `pantheon-rune/`. |
| GNOME | Switch GNOME to the Rune frontend | `gnome-rune/` replaces `bootc_installer/`, `data/` and `flatpak/`. Blocked by the XFCE, Niri, KDE, COSMIC and Pantheon switches, and by #785 (slides), #786 (credits), #787 (second `/var` disk), #788 (local image copy) and #789 (strength line). Before the switch, check that the branding on the Bluefin/Dakota ISO has `slides` and ships their images, as the example in `shared/branding/examples/bluefin/` does: the install video stops playing. Test the tunaOS GNOME ISO, the tunaOS Pantheon ISO and the Bluefin/Dakota ISO, with their recipes and branding. Before you delete `data/`, move what others still use: `frontends/kde/CMakeLists.txt` and `frontends/cosmic/src/capture.rs` read `data/icons/`. Keep `po/` while `shared/i18n/catalogs.py` reads it. The new medium uses `gnome-rune/`. |
