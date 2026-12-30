# How the Rune frontends replace the shipped ones

- Status: Proposed. Nothing switches until the maintainer accepts or amends
  this record. Merging it changes no code, workflow or manifest.
- Date: 2026-12-30
- Issue: [#782](https://github.com/tuna-os/installer/issues/782)
- Related: [#774](https://github.com/tuna-os/installer/issues/774),
  [#443](https://github.com/tuna-os/installer/issues/443),
  [tunaOS#4905](https://github.com/tuna-os/tunaOS/issues/4905) and its
  [ADR 0018](https://github.com/tuna-os/tunaOS/blob/main/docs/adr/0018-image-installer-suite-and-fisherman-retirement.md)

## Context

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
  the ADR retires the current path and the GNOME frontend of this repository,
  and moves the native frontends to another repository.

What differs today between the two sets:

- A Rune frontend draws with a kit that copies the look of the desktop. It is
  not the toolkit of the desktop.
- Each Rune frontend lacks some features of the shipped ones
  ([#775](https://github.com/tuna-os/installer/issues/775)).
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

| Option | Result |
|---|---|
| A. Replace only the frontends in this repository | gnome-setup stays for GNOME and Pantheon (and Tuna). On the medium, the KDE, COSMIC, Niri and XFCE Rune frontends are the native frontends. |
| B. Replace gnome-setup too | One installer core on every desktop. We lose the branch that we share with Utah and upstream, and ADR 0018 must change. |
| C. Replace nothing; drop the Rune frontends | No new risk. Six frontends keep six copies of the pages and words. |

**Recommendation: A.** gnome-setup is maintained with others, so it is not one
of the two sets that we maintain alone. Look at this again if gnome-setup does
not meet the exit criteria of the ADR.

A needs one amendment to ADR 0018: for KDE, COSMIC, Niri and XFCE, "native
frontend" then means the Rune frontend with the kit of that desktop. If the
maintainer wants the real toolkit of each desktop, choose C.

## 2. Is #443 still wanted?

| Option | Result |
|---|---|
| A. The KDE Rune frontend takes its place | Close #443 as superseded. Its test (the KDE cell passes all seven stages) moves to the KDE switch. |
| B. Finish #443 and drop `kde-rune/` | KDE keeps Qt 6 and Kirigami, and stays a separate copy of the pages. |
| C. Finish #443, then switch later | Work goes into code that we plan to delete. |

**Recommendation: A.** The comments on #443 say that the screens of the port
are merged, and `frontends/kde/` already declares the daemon backend. What
stays open is mostly tests and the executor, which the switch needs too. Until the switch,
`frontends/kde/` gets fixes only. It stays shipped.

## 3. The order of the desktops, and what each must pass

| Option | Order | Reason for and against |
|---|---|---|
| A. Native desktops of the ADR first | XFCE, Niri, KDE, COSMIC, Pantheon, GNOME | These four stay after the ADR. GNOME, the reference for the others and the one on the Bluefin media, goes last. |
| B. GNOME first | GNOME, then the others | Only GNOME has a Rune Flatpak and VM test now. But it is the frontend that the ADR retires. |
| C. All six at once | one switch | Shortest time with two sets. One defect stops every desktop. |

**Recommendation: A.** XFCE and Niri go first to prove the switch on two
desktops. COSMIC comes after KDE because #752 already moves its contract code
to the shared/rust folder, so two copies cost less there. If the new medium meets its
exit criteria before Pantheon or GNOME switches, do not switch that desktop:
delete its shipped and Rune frontends, because gnome-setup takes its place.

Before the first switch:

- #752 is merged, and the kit pin is on a default branch (#781).
- The walks against `fishermand` run in CI, and one real install boots (#778).
- Each left-out feature has a keep or drop decision, and each kept one is in
  the shared/wizard folder (#775).

Each desktop must then pass all of these:

1. A Flatpak with the app ID of the shipped frontend (#776).
2. Its job in `e2e.yml` drives the Rune frontend, installs in a VM and boots (#777).
3. The screen contract (`docs/walkthrough/`), the branding copy keys and
   `features.json` show no loss that #775 did not accept.
4. No language of the shipped frontend is lost (#779).
5. A person tried it in a real session of the desktop, with the keyboard
   only, Orca, an input method and the phone page (#780).
6. On the new medium, for KDE, COSMIC, Niri and XFCE: its cell passes what the
   shipped frontend passes there.

## 4. When the old code goes away

| Option | Result |
|---|---|
| A. In the switch PR | No time with two sets. Going back means a revert of a large PR. |
| B. Per desktop, after two releases with the Rune frontend | Going back is a small change to what is published. |
| C. After the last switch | Two sets stay until the end. |

**Recommendation: B.** It follows the two `:stable` promotions of the ADR.
"Two releases" means two runs of `release.yml` from `prod` with no open defect
that blocks an install. During that time the old code gets no new features.
The removal PR deletes the old tree, its workflows and its tests.
`shared/python/` goes when GNOME, XFCE and Pantheon are all gone.

## Issues to file after acceptance

File one in tuna-os/installer for each desktop, in this order. XFCE is first
and Niri waits for it. The other four wait for the Niri switch.

Each body below ends with the same text:

> Gate: all items in "3. The order of the desktops" of
> `docs/decisions/rune-frontends.md`.
> Switch: publish the Rune Flatpak as
> `ghcr.io/tuna-os/bootc-installer:<frontend>` with the app ID of the shipped
> one (`shared/ci/frontends.json`).
> Done when: two releases shipped it with no open defect that blocks an
> install, and a PR removed the old code.

| Desktop | Title | Body, before the common text |
|---|---|---|
| XFCE | Switch XFCE to the Rune frontend | `xfce-rune/` replaces `frontends/xfce/`. First switch. Blocked by #752, #775, #778 and #781. |
| Niri | Switch Niri to the Rune frontend | `niri-rune/` replaces `frontends/niri/`. Blocked by the XFCE switch. |
| KDE | Switch KDE to the Rune frontend | `kde-rune/` replaces `frontends/kde/`. Takes the place of #443: the KDE cell passes all seven stages. Try the keyboard page on a running Plasma. |
| COSMIC | Switch COSMIC to the Rune frontend | `cosmic-rune/` replaces `frontends/cosmic/`. Keep the shared/rust folder. |
| Pantheon | Switch Pantheon to the Rune frontend | `pantheon-rune/` replaces `frontends/pantheon/`. If the new medium already meets its exit criteria, delete both instead. |
| GNOME | Switch GNOME to the Rune frontend | `gnome-rune/` replaces `bootc_installer/`, `data/` and `flatpak/`. Check the Bluefin live ISO, its recipe and its branding. If the new medium already meets its exit criteria, delete both instead. |
