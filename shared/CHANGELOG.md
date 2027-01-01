# shared/ changelog

Each change to a contract in `shared/` gets an entry here, newest first.
[README.md](README.md) has the rules ("How a contract changes").

An entry that changes `recipe/fisherman-recipe.schema.json` has a line of
the form `Recipe schema sha256:` with the hash of the file after the change
(`sha256sum shared/recipe/fisherman-recipe.schema.json`). The newest such
line must match the file. `tests/unit/test_shared_contract_docs.py` makes
sure that it does. Do not edit the hash of an old entry: add an entry.

An entry that changes a contract file also has a `Contracts version:` line
with the new value of `VERSION`, and a `Contracts sha256:` line with the
digest of the contract files. `python3 shared/ci/contract_version.py`
prints both lines. README.md says which files are contract files and which
change increases which part of the version.

The history before 2026-11-10 comes from `git log`. It has the recipe
schema only.

## 2027-01-01: the xfce frontend on Rune follows the theme while it is open (#902)

- Changed (`wizard/src/xsettings.rs`, `wizard/src/lib.rs`): the Xfce theme name
  is read again while the window is open; a `-dark` theme gives the dark look,
  `HighContrast` the high contrast look, and `HighContrastInverse` both.
  Only `xfce-rune` uses it. The other frontends have nothing to do.
- PATCH: no reader sees a change in its fields.

Contracts version: `2.26.2`
Contracts sha256: `40510127bdd15e26e07077d56c3a1d152012a3f4262880353414203339abf8f7`

## 2027-01-01: xfce-rune follows Xfce's window scaling on X11 (#901)

- Added: `wizard/src/xsettings.rs`, which reads `Gdk/WindowScalingFactor` from
  Xfce's `xsettings.xml`. xfce-rune uses it; the other frontends on Rune do not yet.
- The six shipped frontends have nothing to do.
- PATCH: no reader sees a change in its fields.

Contracts version: `2.26.1`
Contracts sha256: `9b1526f3f754071ab6fd16fe970b2aca2c41e5d6006b234cb7bd1dc74820ee78`

## 2027-01-01: what the Rune frontends have beside the shipped ones (#774)

- Added: `walkthrough/features-rune.json`, one manifest for the six frontends
  on Rune, with the tests that hold each cell and what they leave out.
  `walkthrough/features.py` writes it into `docs/PARITY.md`.
- Added to `wizard/`: the store link, the lines `done_verification` and
  `done_receipt_*`, the check of the image and the images in the bootc storage
  of this computer, `assets.welcome_image` and `assets.complete_image`, the
  copy keys that it did not ask for, and a button that copies the log of a
  failed install.
- Added: the picture `done-details` of the wizard.
- The six shipped frontends have nothing to do.

Contracts version: `2.26.0`
Contracts sha256: `c445eee2e7dbec8e6df8e42bc14cefc310ecd2293e555b19efdf12ea952f8355`

## 2027-01-01: the frontends on Rune show the recovery key of the install

- Changed (`wizard/src/install.rs`): the recovery key page shows `recoveryKey` of
  the `complete` event and does not enrol it again. Without one (an older
  daemon, or a passphrase set after the install) it makes and enrols a key as
  before, on `luksNode` when the daemon names it.
- Clarified (`flow/screens.yaml`, `flow/README.md`): both fields come from
  tuna-os/fisherman#622 and not from #500.
- The six shipped frontends have nothing to do: a key that they enrol replaces
  the one of the install.
- PATCH: no reader sees a change in its fields.

Contracts version: `2.25.2`
Contracts sha256: `5a783fdae7f422da0ddfe4aba74de69d2a8a439bc075e44c3bdb4963d9ad4e6e`

## 2027-01-01: long facts of the question before the install (#779)

- Added: `wizard::preview::long_facts` and `wizard/testing/long_facts.rs`, a
  test that each frontend on Rune runs: the details of the question before the
  install are shown whole, also a sentence with no value and an image reference
  with a digest.
- The six shipped frontends have nothing to do.

Contracts version: `2.25.1`
Contracts sha256: `140ac781c2bdc55616b7052894bfdaf52e75b767554c056c686b9ae318b0077d`

## 2026-12-31: the frontends on Rune get what the closed pull requests had

- Added: on a live medium with fishermand the first page can offer
  "Accessibility" (`wizard/src/access.rs`): the screen reader, and on COSMIC the
  size of the display. Both change the session at once and go to the new system
  in `ConfigureTarget` `accessibility`. A frontend says in its `Desktop` how
  (`screen_reader`, `scales`); COSMIC and XFCE do, the others offer nothing.
- Added: the details of the question before the install say what is on the disk.
- Changed: a language names its country and not the code of it
  (`names::language_and_country`, from iso-codes), and the time zones leave out
  the old names that tzdata keeps.
- Changed: `device_lost` and `repart_failed` of the daemon have a plain line. The
  daemon's own message goes to the install log.
- The six shipped frontends have nothing to do.

Contracts version: `2.25.0`
Contracts sha256: `020fc60b0041c3d178b5de067ca46ec0ff3f214879de972926f30451055ad2ea`

## 2026-12-31: the frontends on Rune hold Install for a blocked source (#774)

- Changed: without the daemon, when the recipe asks for a feature that the
  image's bootc lacks (`unifiedStorage`), the question before the install says
  so and the install cannot be started. The shipped frontends already did this.
- The six frontends in `frontends/` and the GTK frontend have nothing to do.

Contracts version: `2.24.2`
Contracts sha256: `62ebeff66422f9b1ac46f166d9dcedee4b8276b752879ea2d4fba3cfa726a241`

## 2026-12-31: a missing SecureBoot variable means Secure Boot is off

- Fixed: `secure_boot_off_at` (Rust) reads a firmware with no `SecureBoot`
  variable as off, as fisherman does. The frontends on Rune sealed the disk
  to the TPM on such a machine (tuna-os/ohio#590). With no `/sys/firmware`
  in sight nothing is known, as before. The six shipped frontends have to do
  nothing.

Contracts version: `2.24.1`
Contracts sha256: `6eeafa57d234fe22ee0e8c7c53a3d1243746ad19b557fee667d229846811a6b8`

## 2026-12-31: a failure line for bootloader_failed

- Added: `branding/copy-defaults.json` has `validate_bootloader_failed`, the
  failure-page line for fisherman's new failure code `bootloader_failed`
  (tuna-os/fisherman#618). The fisherman pin moves to that change. A frontend
  that reads the defaults has nothing to do.

Contracts version: `2.24.0`
Contracts sha256: `290ad0bf8027130075e8d8c19c6ae1c9723181a6a4c523d67df50a614e8f3054`

## 2026-12-31: the end-to-end driver of the frontends on Rune can encrypt the disk (#804)

- Added: `wizard/src/drive.rs`, the driver of the end-to-end test, encrypts the
  disk with a passphrase when `BOOTC_TEST_ENCRYPT` is set. Only `kde-rune`
  uses it. No frontend in `frontends/` uses it, and no reader has anything to
  do.

Contracts version: `2.23.3`
Contracts sha256: `647372a11351dbbba0cddec0fc64c1d1dfad31af0e69259e13a97c0287563e1b`

## 2026-12-31: a Japanese input method check for the frontends on Rune (#825)

- Added: `wizard/scripts/input-method.py`, which types Japanese into the name
  fields of a `<name>-rune/` with Fcitx 5 and Anthy. No frontend in
  `frontends/` uses it, and no reader has anything to do.

Contracts version: `2.23.2`
Contracts sha256: `6eed2cb126a4d2dacf59d67135eb63a193a00f89045d43bbab38af2ddbaeaa3f`

## 2026-12-31: a keyboard walk for the frontends on Rune (#825)

- Added: `wizard/testing/keyboard_walk.rs`, a test that the `tests.rs` of each
  `<name>-rune/` uses. It goes from the first page to the last with the
  keyboard alone, against `fishermand --mock`. No frontend in `frontends/`
  uses it, and no reader has anything to do.

Contracts version: `2.23.1`
Contracts sha256: `e74fdfb6ef1ffa7a7105b818fa6171f29f45b532e677b820a8646224a6b3e113`

## 2026-12-31: the phone's form moved to `shared/companion/` (#807)

- Added: `companion/form.html`, moved from the text in
  `bootc_installer/utils/phone_companion.py`, which the switch to
  `gnome-rune/` will delete. The form itself did not change.
- Added: `python/bootc_shared/companion.py`, which reads it. The GNOME, XFCE
  and Pantheon builds install the file beside the package.
- `shared/wizard/` embeds the same file. Recipes do not change.

Contracts version: `2.23.0`
Contracts sha256: `9054c4ee41abad251c9d0799e36e69e8401be8636a24f1aa2441b342ba1774d5`

## 2026-12-31: the wizard on Rune offers a second disk for /var (#787)

- Added: the disk page of `wizard/` offers a second disk for /var, with a
  keep-existing-data choice, and writes `varDisk` into the recipe. The
  frontends on Rune use it, with the deprecated `fisherman` command only:
  the daemon request has no field for it. It is not offered for composefs or
  ZFS, never the system disk, and not a disk that is too small. It takes no
  encryption. Its words have German entries in `wizard/po/de.po` and French ones in
  `wizard/po/fr.po`.
- Added: `Wizard::var_possible`. GNOME on Rune, where a tap on a disk goes on,
  keeps Next on the disk page when a second disk can follow.
- GNOME has its own /var disk choice. The five frontends in `frontends/` do
  not use this one and have nothing to do.

Contracts version: `2.22.0`
Contracts sha256: `c798d7f4558e1d02e78e4ce225f2a7fbdc2b3a97b13eb4fedd0b0ef746d3d121`

## 2026-12-31: pictures of the frontends on Rune in other settings (#825)

- Added: `wizard/scripts/variants.sh` pictures every page small, at scale 2,
  dark and in high contrast, and fails when a setting changes nothing.
- The six frontends in `frontends/` and the GTK frontend have nothing to do.
  Recipes do not change.

Contracts version: `2.21.1`
Contracts sha256: `43d5a5de82bdfc398950a3a2b978bc55300248be40d3473071f0becae5f10652`

## 2026-12-31: the wizard on Rune can copy this computer's system (#788)

- Added: `wizard/` offers to install from the bootc storage of this computer
  (#267), with the copy keys of `probe/` and `progress/` in
  `wizard/po/bootc-wizard.pot`. The download row names the image it downloads
  (`source_reuse_download_detail`). The choice is experimental, never the default,
  never on live media, and exists only with the fisherman command, not with the
  daemon. The six Rune frontends draw it. The six shipped frontends already
  offer it and have to do nothing.
  The new messages have entries in `wizard/po/de.po` and `wizard/po/fr.po`,
  machine-written and not reviewed by a native speaker.

Contracts version: `2.21.0`
Contracts sha256: `176cdd301dc6a3f28d9856d56fced42fe360c750f567f6dbd5faf8aaaf1056c9`

## 2026-12-31: the app icon moved to `shared/icons/` (#807)

- Added: `icons/hicolor/scalable/apps/org.bootcinstaller.Installer.svg`,
  moved from the root `data/icons/`, which the switch to `gnome-rune/` will
  delete. GNOME and `gnome-rune/` install it. The KDE and COSMIC screenshot
  captures read it. The icon itself did not change.
- The Niri, XFCE and Pantheon frontends do not use it. Recipes do not change.

Contracts version: `2.20.0`
Contracts sha256: `2d24046be1400bee1ca95515f5deb9db90ca9f3272f2d3c0dc8ab09ababb07f8`

## 2026-12-31: still slides during the install (#785)

- Added: `branding.json` may have a top-level `slides` list
  (`branding/README.md`, "Progress slides"). `rust/` reads it, and `wizard/`
  shows those slides on the progress page, or else the `carousel` of the image
  that is installed. The six frontends on Rune use it. GNOME, KDE, COSMIC,
  Niri, XFCE and Pantheon as they ship do not show the slides yet.

Contracts version: `2.19.0`
Contracts sha256: `1246990606ea262736e8590de0b085d38bf944d63a3a45780d0120789d429041`

## 2026-12-31: credits in the wizard on Rune (#786)

- Added: `wizard/` has a credits dialog, opened from a button on the Welcome
  page. The button shows only when the credits file is set and names at least
  one person.
- Added: the wizard on Rune, on every desktop, now reads
  `extensions.gnome.credits` from the branding file, the key that GNOME reads.
  There is no new key. The six shipped frontends have to do nothing.
- Added: `wizard/po/de.po` has the German line of the credits dialog, and
  `wizard/po/fr.po` the French one.

Contracts version: `2.18.0`
Contracts sha256: `1b1dd3c2d207868f306e69504039995050020215ad8fc14e566d2a4db7f22862`

## 2026-12-31: the wizard has a full French catalog

- Added: `wizard/po/fr.po`, French for every message in
  `wizard/po/bootc-wizard.pot`. The frontends on Rune had French only for the
  messages that the GTK frontends share word for word, so a switch to them
  would have lost the French that XFCE and Pantheon ship. A test now holds the
  French and German catalogs to the template. The new messages are
  machine-written and have had no native speaker's review. The
  six shipped frontends have to do nothing.

Contracts version: `2.17.0`
Contracts sha256: `3cb1c4f1235d42e7b3fb1eeb20501803a880fb22d69dcfaeb9218bc34d4ad80b`

## 2026-12-31: password and passphrase strength in the wizard on Rune (#789)

- Added: `wizard/` shows "Strength: weak", "fair" or "strong" under a password
  or passphrase of at least 8 characters, also on the new
  screen `passphrase`. It is advice and never blocks Next. The three sentences are in `wizard/po/bootc-wizard.pot`, with German in
  `wizard/po/de.po`. The six frontends on Rune use it. The six shipped
  frontends do not.
- The account page of `wizard/` has the computer name in a block of fields of
  its own. COSMIC and Xfce on Rune keep its name in line with the others.
- Added: `Screen::blocks_without_advice` and `Block::is_secret`. Niri and
  COSMIC on Rune choose the size of the head of a page by them, so that the
  line does not change it while someone types.

Contracts version: `2.16.0`
Contracts sha256: `93dceb2e459f117cc4e3eb3dac2d8ae7022d11e0cb7309132f22ae171077a5c1`

## 2026-12-31: the Rune installers follow GNOME Setup's steps

- `wizard/`: the page `confirm` is gone. The last page before the install asks
  in a dialog, with the facts under Details. The dialog keeps the screen id
  `confirm`.
- `wizard/`, `rust/`: with fishermand, a disk passphrase is asked after the
  install, on the new screen `passphrase`, and enrolled with
  `io.systemd.CryptEnroll.Enroll`. It needs a fishermand that accepts an empty
  passphrase in `Install`.
- The deprecated `fisherman` command asks before the install, as before.
- `wizard/`, `rust/`: with fishermand and Secure Boot off, the disk is not
  sealed to the TPM. The person sets a passphrase, as with no TPM. The wizard
  reads the firmware's variable, because the daemon's probe does not say.
- `probe/`, `e2e/`: the fisherman pin moves, and its probe reports
  `system.secure_boot`. The fixtures carry it, and the preselection of 2.14.0
  takes effect.
- Used by the six frontends on Rune. The shipped frontends do not change.

Contracts version: `2.15.0`
Contracts sha256: `07dea31492173c54d2d5992b5fbbefa60d75bd320d049e7a3a50209eaee5549a`

## 2026-12-31: a search on the frontends on Rune shows what it found (#774)

- Changed: typing in a search scrolls its list to the first row found, and
  clearing it scrolls back to the pick. The list kept its old place before,
  which hid the first matches above it.
- The six frontends in `frontends/` and the GTK frontend have nothing to do.

Contracts version: `2.14.2`
Contracts sha256: `44467288bd0cb6f6eb15bc15164823c6dc2074a4753a205013ae8178a8b02c5a`


## 2026-12-31: what each desktop of the frontends on Rune has of its own (#774)

- Changed: the frontends on Rune offer the phone form only on GNOME. The shipped
  KDE, COSMIC, Niri, XFCE and Pantheon frontends do not have it (#293), so the
  ports do not either. A `wizard::Desktop` says whether it has it.
- Changed: "Network settings" opens the desktop's own tool first. Where that
  tool is not there, the order of `hardware::network_settings_command` holds.
- The six frontends in `frontends/` and the GTK frontend have nothing to do.
  Recipes do not change.

Contracts version: `2.14.1`
Contracts sha256: `1c26640256f6fb03d994a7c289125d700dd7be94fc19e10953c272c028a56737`

## 2026-12-31: the probe reader says when Secure Boot is off

- Added: `secure_boot_off(result)` in `python/bootc_shared/probe.py`, true
  only when `fisherman probe --json` reports `system.secure_boot` as false
  (tuna-os/ohio#590). GNOME then preselects a passphrase without the TPM and
  says on the TPM choices that anyone who has the computer can open the
  disk. KDE, COSMIC, Niri, XFCE and Pantheon do not use it yet. The field
  needs a newer fisherman pin; until then nothing changes.

Contracts version: `2.14.0`
Contracts sha256: `fec033d6c939b21ee67dc82aa6f060b2e7031312530ad5542c58dfd20de961ae`

## 2026-12-31: the wizard has a German catalog

- Added: `wizard/po/de.po`, a German translation of the messages of the
  wizard. It was machine-written and has had no native speaker's review.
  `wizard/po/bootc-wizard.pot` now holds the messages of every source file of
  the crate and of `rust/`, and the lines of `branding/copy-defaults.json`
  that the wizard shows without words of its own (`step_*`, `validate_*`,
  `confirm_plan_*`, `filesystem_*`). A new one needs a German entry. The
  install log, a backend message with no `validate_*` line, and names that
  come from the system or the image catalog stay as they are.
- Changed: the wizard translates those lines. A product's own line in `copy`
  is shown as it is. The `filesystem_zfs_label` line now shows, where the
  wizard showed `zfs`. `wizard/build.rs` keeps messages that differ only in
  case and sentences that continue over two source lines.
- Changed: a disk without a name and a problem with a field follow a language
  that is picked in the wizard after they were read.
- Added: `step_copy_id` in `rust/`, the `step_<id>` copy line of a daemon
  step. `disk_title` there is public, for a frontend that changes its language.
  The six `<name>-rune/` folders use the wizard. They are not shipped. The six
  shipped frontends have to do nothing.

Contracts version: `2.13.0`
Contracts sha256: `97effbe194a9a21e11208f6b6db3ba440fb5a020ec426b771d6e932536819eb1`

## 2026-12-31: the Flatpaks of the frontends on Rune are pictured (#776)

- Added: `wizard/scripts/flatpak-pictures.sh` and
  `wizard/scripts/window-pictures.py`. CI installs the Flatpak of each
  frontend on Rune and pictures its windows on a virtual X server, with a
  test product and the desktop's icon theme on the host. What a frontend
  shows and what it writes to the recipe do not change. The five frontends
  in `frontends/` have nothing to do.
- Added: `audit.py --no-snap` for these release builds. It leaves out the
  Japanese font check, which needs `--snap`.

Contracts version: `2.12.4`
Contracts sha256: `12b2b1fa64a1b4ee702c317f4d8ad26c844971f6590dc91b8fc777d7b31ef5c0`

## 2026-12-31: the page audit of the wizard on Rune checks Japanese (#811)

- Fixed: `wizard/scripts/audit.py` fails when the language page draws Japanese
  without a Japanese font. It now takes the frontend's binary before the folder
  of pictures: `audit.py BINARY DIR`. The six shipped frontends have to do
  nothing.

Contracts version: `2.12.3`
Contracts sha256: `3c27e1eea150c2bed5cc286e67674f98622a685bfda339f07cf449b5d93de526`

## 2026-12-30: page defects of the wizard on Rune (#811)

- Fixed: `wizard/` names the minimum size that fishermand reports on the "No
  disk found" page. Before, the page always said 50 GiB. The sentence in
  `wizard/po/bootc-wizard.pot` now has `{minimum}`, so a translation of it has to
  keep that name.
- Fixed: `Icon::Welcome` without an icon theme is a computer. Before, it
  looked like a download.
- Fixed: a preview of a page scrolls to the row that is chosen. The six
  shipped frontends have to do nothing.
- Changed: the preview of a failed install has a log that is longer than its
  box, so that a picture and a test can show that it scrolls. Only the pictures
  and tests of the Rune frontends see it.

Contracts version: `2.12.2`
Contracts sha256: `09e9a125e94c178335163f708d0b97fc9dc28df91f7dec1e196dab5dcb817aa6`

## 2026-12-30: the wizard on Rune says what it left out or could not do

- Fixed: `wizard/` says that another installation is running. Before, it said
  that the disk was not changed.
- Fixed: choices that fishermand refuses at the install stop it.
- Fixed: a recipe for `--autoinstall` that names another image than the one
  that runs is refused with fishermand, which would install the running one.
- Fixed: the restart works when fishermand has died. The six shipped
  frontends have to do nothing.

Contracts version: `2.12.1`
Contracts sha256: `214f7a685918e56b4f5dae86e0abe8a0b8c34e379695e20a3c3b0f6e095d78bb`

## 2026-12-30: the wizard on Rune meets the slides of `dev`

- Changed: `branding/` has the still `slides` of `dev` beside the crates
  that the frontends on Rune use. No frontend has to do anything.

Contracts version: `2.12.0`
Contracts sha256: `a048b82c77d3ca7c86fc2769b2be87aadcac42a4a81fd92804e2c18811848bbc`

## 2026-12-30: the wizard on Rune asks before each erase

- Fixed: `wizard/` warns and asks before each install that takes the whole
  disk. Before, it did not ask when fishermand reported no data, and
  fishermand does not report a filesystem without a partition table.
- Fixed: a cancel that comes before fishermand begins is sent again when it
  begins. Before, it was lost, and the install went on.
- Fixed: no disk can be chosen while the wizard looks for disks again.
  Before, a late answer could change the target disk.
- Fixed: the wizard always sends `autologin`. Before, automatic login stayed
  on when it was turned off for a second attempt. The six shipped frontends
  have to do nothing.

Contracts version: `2.11.1`
Contracts sha256: `0610f2b1c9f12b733010305da924766a62b3fd08d564406a8c4c87a3e5c14ac1`

## 2026-12-30: look-again buttons on Rune have a refresh icon (#777)

- Added: `Icon::Refresh` in `wizard/`. "Recheck", "Look again" and "Try
  again" use it, where they had the icon of a restart. The six `<name>-rune/`
  folders draw it with no change of their own. They are not shipped. The six
  shipped frontends have to do nothing.

Contracts version: `2.11.0`
Contracts sha256: `5b803024d1cc512e2eb4a4de3348ebbd9899654da73d867dbc2607ecbe2ec9ac`

## 2026-12-30: the wizard's fishermand walks run in CI (#778)

- Changed: a test of `wizard/`. With `FISHERMAND_REQUIRED` set, a walk that
  has no daemon or no scenario fails, where it was left out. CI builds
  `fishermand` from the submodule and sets it. What a frontend shows and
  what it writes to the recipe do not change. No frontend has to do
  anything.

Contracts version: `2.10.1`
Contracts sha256: `2623a52575063f610747378f4035987a18550bdf023e4eebed99e7ce1813d377`

## 2026-12-30: the frontends on Rune share one wizard

- Changed: `wizard/`, the crate `bootc-wizard`, has the pages as data, every
  word and icon, the choices and rules, and the install through fishermand.
  It had only the parts of the GNOME port that drew nothing. The
  six `<name>-rune/` folders use it, and only draw. They are not shipped. The six
  shipped frontends have to do nothing.

Contracts version: `2.10.0`
Contracts sha256: `80c1599f341fdfec06a9f342cdd730f2fea6aeae18b9f59cd7199cf601c3a659`

## 2026-12-30: the contract code of the Rust frontends is one crate

- Added: `rust/`, the crate `bootc-shared`. Its modules come from
  `frontends/cosmic/src`, with their tests, and COSMIC now takes them from
  here. What COSMIC shows and what it writes to the recipe do not change. No
  other frontend has to do anything. A new Rust frontend uses the crate.
- Added: what a frontend that draws the catalog as a tree needs. An image
  has its `icon` and the `groups` around it. `Branding` has the `extensions`
  of the file, and says whether a file was read. `i18n::install` can be
  called again, when the user picks a language.
- Fixed: `Branding::text_with` filled `{name}` with the name of the product
  also when the caller gave one, as Python does not do. No line of COSMIC
  gives a name.

Contracts version: `2.9.0`
Contracts sha256: `c0cafef64162f41ca52db2f5bfd3e927cbaa6d729973c570975cab19fc4cfba9`

## 2026-12-30: still slides in the branding file (#785)

- Added: an optional `slides` list in `branding.json` (`branding/README.md`,
  "Progress slides"): `title`, `description` and an optional `image`. The
  Bluefin example has two. No frontend renders the key yet; the Rune
  frontends will after #752. The GNOME `video` key stays.

Contracts version: `2.8.0`
Contracts sha256: `38e77380acec8bc5509c57c142bbce2f4a458988de635697ab01c05b3ada57eb`

## 2026-12-29: count changed pixels the same on ImageMagick 6 and 7 (#743)

- Fixed: `changed_pixels()` in `walkthrough/parity_report.py` read the output
  of `compare -metric AE` as a pixel count. ImageMagick 7.1.2 prints another
  quantity. The pixels are now counted from a difference image, with `magick`
  or `convert`. All six frontends get the new counts in their next report.

Contracts version: `2.7.1`
Contracts sha256: `8d8b65fbf91d64844df42b4ce1763881e766c803c1eb337c1fd791e1a91884f9`

## 2026-12-29: refuse a live image the catalog lacks, XFCE and Pantheon (#717)

- Added: `CatalogMatchError` and `check_live_image` in
  `python/bootc_shared/catalog.py`. XFCE and Pantheon use them; GNOME has its
  own check with the same rule. KDE, COSMIC and Niri have their own checks too.
- Changed, XFCE and Pantheon: "Install this system" no longer starts when a
  catalog file is there and has no leaf for the live image
  (recipe/README.md, "Refuse a live image the catalog lacks").

Contracts version: `2.7.0`
Contracts sha256: `d892ef845223123ae7043fb67641bd4cf7ca03161ba44131aa15bb383701c6f7`

## 2026-12-29: an unnamed disk is named by its path

- Changed, all six frontends: when the plan reports no model for the target
  disk, `confirm_plan_target` gets the disk's device path as `{model}`, not
  `confirm_plan_unknown` (#712). That word is left for a disk with no path.
- Changed: `source_check_reason_host_not_bootc` is in plain words. No key is
  added or removed.

Contracts version: `2.6.2`
Contracts sha256: `3eeaa4bd26d8768fbecf7ecc68ab1f67a0c37a911d762bb8f1b9f41593339cef`

## 2026-12-23: contract and capability declarations, KDE

- Added, KDE: `contracts` and `backends` in `frontend.json`, and negative
  tests that hold the code to them (#684). All six frontends now have a
  declaration, and `ci/frontend_contracts.py` exempts none.
- Changed, KDE: on the daemon backend, the log says why there is no install
  plan and no source check. Before, both were left out silently.
- Not changed: the other five frontends. No contract file changes.

## 2026-12-23: contract and capability declarations, Niri and COSMIC

- Added, Niri and COSMIC: `contracts` and `backends` in `frontend.json`, and
  negative tests that hold the code to them (#684).
- Changed, Niri: on the daemon backend, `plan` and `source-check` exit 2 with
  the reason and do not run the recipe CLI. The confirm page starts neither,
  and does not show the "Selected image" section. Before, both ran the CLI
  of the other backend. The legacy backend does not change.
- Not changed: the behaviour of COSMIC, and KDE, which has no declaration
  yet. No contract file changes.

## 2026-12-23: contract and capability declarations, XFCE and Pantheon

- Added, XFCE and Pantheon: `contracts` and `backends` in `frontend.json`,
  and negative tests that hold the code to them (#684). No frontend changes
  its behaviour.
- Not changed: KDE, COSMIC and Niri, which have no declaration yet. Prose
  only: no contract file changes.

## 2026-12-23: contract and capability declarations, GNOME first

- Added: `contracts` and `backends` in the metadata file of a frontend
  (README.md, "What each frontend declares"). A change of `VERSION` now also
  needs a change of `contracts.version` in each declaration (#684).
- Changed, GNOME: it refuses to start when the variables of
  `backend/README.md` name the daemon, which it does not support. Before, it
  ignored them and used the recipe CLI.
- Not changed: the other five frontends, which have no declaration yet. No
  contract file changes.

## 2026-12-23: probe, the README agrees with the frontends

- Corrected, `probe/README.md` (#526): the daemon backend, the command in a
  Flatpak, the requirements gate of each frontend, the path of
  `format_size`, and Pantheon in the reader tables. No frontend changes.
  Prose only: no contract file changes.

## 2026-12-23: progress, the install log in Niri, XFCE and Pantheon

- Changed, Niri: an install through `fishermand` writes `install.log`, as
  `progress/README.md`, "Install log", says (#457). Before, it wrote
  nothing there.
- Changed, Niri, XFCE and Pantheon: a log that cannot be opened or written
  gives one warning on stderr and does not stop the install. The recovery
  key stays out of the log tail then too.
- All six frontends now follow the section. Prose only: no contract file
  changes.

## 2026-12-23: progress, the install log in KDE

- Changed, KDE: `install.log` follows `progress/README.md`, "Install log"
  (#457). Before, KDE wrote one `install-<timestamp>.log` for each run in
  its application data directory. Those files stay where they are. The done
  page shows the path in a Flatpak too. Prose only: no contract file
  changes.

## 2026-12-22: Flatpaks build with Go 1.26.12 (#427)

- Changed: `shared/flatpak/go.json` moves from Go 1.26.1 to 1.26.12, which has
  the compiler fixes for CVE-2026-27143 and CVE-2026-27144.
- No schema, report field or frontend behaviour changes.

Contracts version: `2.6.1`
Contracts sha256: `a1348bdd3c39745dbb55207f1e73089bf0c4e6b2cbca225455e6dec9bea33fcc`

## 2026-12-22: progress, the install log

- Added: `progress/README.md`, "Install log": one path rule, append-only,
  one `=== install started … ===` header per run, and each redacted line
  written as it arrives (#457). Prose only: no contract file changes.
- Changed, COSMIC: `install.log` follows it, and the log card shows the
  path. Before, COSMIC replaced the file at the end of each install and
  showed no path.
- Not changed: the other five frontends. Niri writes no log on its
  `fishermand` path, XFCE and Pantheon cannot install without a log,
  and GNOME and KDE use other files. The table in the section lists
  what remains.

## 2026-12-22: progress, the install log in GNOME

- Changed, GNOME: `install.log` follows `progress/README.md`, "Install
  log" (#457). Before, GNOME wrote `fisherman-output.log` in its cache
  directory, and each run removed the log of the run before. GNOME still
  removes that old file, which can hold a recovery key. The log dialog
  shows the path. "Copy log", the log dialog, the failure hint and the
  recovery-key scrub use only the current run.
- Added: `progress/README.md` lists the app IDs, and says that the log is
  state, not cache. Prose only: no contract file changes.

## 2026-12-22: one rule for the backend and its sockets (#538)

- Added: `backend/` has the rule that selects `fishermand` or the recipe
  CLI, and the socket paths, with `cases.json`. `bootc_shared.backend` is
  the Python resolver. KDE, COSMIC, Niri, XFCE and Pantheon use the rule.
  GNOME has no daemon path yet.
- Changed: XFCE and Pantheon use the daemon when its socket is there. They
  used the recipe CLI unless a person asked for the daemon. An unknown
  value is now auto and a log line there, not an error.
- Changed: `TUNA_INSTALLER_BACKEND=recipe` is `legacy` on Niri and COSMIC
  too. KDE and Niri do not take a regular file for a socket.
- Changed: `FISHERMAND_SOCKET_DIR` moves the sockets of Niri and COSMIC
  too. On KDE, `TUNA_FISHERMAN_SOCKET` now wins over it for each interface.
- Deprecated: `BOOTC_INSTALLER_BACKEND` and `TUNA_USE_FISHERMAND` (use
  `TUNA_INSTALLER_BACKEND`), `TUNA_FISHERMAND_SOCKET` (use
  `TUNA_FISHERMAN_SOCKET`) and `FISHERMAN_SOCKET_DIR` (use
  `FISHERMAND_SOCKET_DIR`). Each one still works, in each frontend. #538
  tracks the removal.

Contracts version: `2.6.0`
Contracts sha256: `894a60e98cc836c22221ba113488c18c222e49a8be7304b7173ccd48a2e55f01`

## 2026-12-19: handoff wire-spelling conformance cases (#454)

- Changed: new `probe/handoff-cases.json` feeds `migrate`, `soft_reboot` and
  `reboot` to each frontend's probe parser; `flow/screens.yaml` states the
  wire spelling `soft_reboot`.
- No schema, report field or frontend behaviour changes.

Contracts version: `2.5.2`
Contracts sha256: `a451c02707ee5b08d07da4b98097b5455dc8b194a42de86d3d769e46329cf9a0`

## 2026-12-19: flow screens: niri status

- Changed: `flow/screens.yaml` marks the screens that the niri frontend now
  renders (`try-or-install`, `prerelease`, `eula`, `rst`, `wipe-or-free`,
  `recovery-key` with QR, `handoff`).
- No schema, report field or frontend behaviour changes.

Contracts version: `2.5.1`
Contracts sha256: `9309ec4e4ada76a856ee36bf9c4ef29b3845643e1bc17c3b45185d56a8267ca7`

## 2026-12-19: fishermand enrols the recovery key and returns recoveryKey and luksNode

- Changed (`flow/screens.yaml`, `flow/README.md`): on every encrypted
  install (encrypted installs only for now; `Validate` refuses
  `encryption.type: none` with `unsupported_config`), `fishermand` enrols a
  recovery key itself during `io.tunaos.Fisherman.Install` (a TPM-only disk
  must never be left with only the TPM2 slot, not even until the frontend
  acts) and returns `recoveryKey` and `luksNode` in the `complete` event
  (proposed, lands with #500; #502).
- Frontends show `recoveryKey`, pass `luksNode` (never the whole-disk path)
  to `io.systemd.CryptEnroll.Enroll`, and call `MakeRecoveryKey`/`Enroll`
  only as a fallback if a daemon omits `recoveryKey`.
- Clarified `handoff-error` under `mock_scenarios` alongside
  `recovery-key-error` and `passphrase-enroll-error`.
- MINOR: adds the proposed `recoveryKey` and `luksNode` fields to the
  `recovery-key` / `install` flow contract.

Contracts version: `2.5.0`
Contracts sha256: `c96aee7286ddc6ab7f34f5586d5bcf004d73c3659021e74eed4a8c867cf99db0`

## 2026-12-17: the walkthrough page drops the STE markers

- Changed: `walkthrough/aggregate.py` no longer wraps the gap list of
  `docs/walkthrough/README.md` in `ste-disable`/`ste-enable` comments, and
  its comments no longer refer to the STE prose check, which the
  organization removed. The page shows the same text.
- Used by: `walkthrough.yml`, which builds the page. No frontend reads it.
- PATCH: no reader sees a change in its fields.

Contracts version: `2.4.1`
Contracts sha256: `75e952ff082d4809cd5cfabdd0c949b93cae397852228bdd0b90a4ae5f17def2`

## 2026-12-14: the Pantheon frontend joins the frontend tables

- Added (optional, additive): a `pantheon` entry in `walkthrough/aggregate.py`,
  `walkthrough/features.py`, `walkthrough/parity_report.py` and the frontend
  enum of `walkthrough/features.schema.json`; a `pantheon` target in
  `i18n/templates.py` and `i18n/catalogs.py`; `pantheon` rows in
  `ci/frontends.json`, `ci/flatpak_sbom.py`, `ci/published_freshness.py` and
  `e2e/test-credentials.json`.
- Used by: the new Pantheon frontend (`frontends/pantheon/`). The other four
  frontends read none of the new entries and do not change.
- MINOR: a new value in the features schema is an addition that an old reader
  cannot read.

Contracts version: `2.4.0`
Contracts sha256: `b47fc01ebdd9e0308de5ea29d560e4b6d91f22b0fb2e6e7188d69a7525785b06`

## 2026-12-11: the daemon keeps no unencrypted choice

- Changed text: `flow/screens.yaml`, the `disk-passphrase` note. It says the
  daemon keeps no unencrypted choice: it refuses `none` (#465). The question
  was open; it is closed. Keys, fields and failure states do not change.
- `flow/README.md`: the open question is closed (Markdown, not a contract file).

Contracts version: `2.3.4`
Contracts sha256: `4fa5cd2ea568d22dd72b282bf855cbccde688cbb6edd48d3d4de1691ac8e7fa6`

## 2026-11-25: no program names in the copy; the RST page warns

- Changed text: the lines of `branding/copy-defaults.json` that named
  fisherman say "the installer", or do without. The keys and placeholders
  do not change. `done_receipt_*` lines that name the command
  `fisherman verify` keep it: the person types it.
- `flow/screens.yaml`, `rst`: the page does not block, as in gnome-setup
  at the pinned commit (31edecb4). The open question is closed.

Contracts version: `2.3.3`
Contracts sha256: `7536da0e481b23dfe1da97412d6ef9c2dbc122969cfb275ffd8a2773335cd79d`

## 2026-11-25: readiness stamps a window that is already mapped

- Fixed: `python/bootc_shared/readiness.py` `arm()` writes the stamp at once
  when the window is already mapped. Before, a window that calls
  `show_all()` in its constructor (XFCE) was mapped before `arm()` ran, the
  `map` signal did not fire again, and no stamp existed on a live boot.
- No report field changes, and no frontend changes.

Contracts version: `2.3.2`
Contracts sha256: `a118fec7f1decc088466b87ac00928830047a1cc8a6d98317c0100dfcb2c58ee`

## 2026-11-25: the walkthrough page keeps UI text in its table cells

- Fixed: `walkthrough/aggregate.py` writes each caption, each text excerpt
  and each gap message on one line, and escapes `|`, `<` and `&`. Before, a
  line break in the widget text of a page ended the table row of that page
  in `docs/walkthrough/README.md`. The STE check then counted the UI text
  as prose, and `dev` went above `.ste-budget`.
- Changed: the fixed text of the page has no STE finding, and its legend is
  a table. The gap messages are in an `ste-disable` block. The page adds
  no finding to `.ste-budget`, and `walkthrough.yml` makes sure of that
  before it commits the page.
- Fixed: `walkthrough/features-gnome.json` has the text of
  `recovery_key_not_in_log` that #456 put in `docs/PARITY.md` by hand: GNOME
  redacts log lines before it writes them (#429). The table and its source
  agree again, and `tests/unit/test_parity_features.py` passes.
- No report field changes, and no frontend changes.

Contracts version: `2.3.1`
Contracts sha256: `71d4284a5bd787161fd0cc76948c7907bf94121797412487feb923a47f664542`

## 2026-11-25: feature rows for the shared flow screens

- Added: nine rows in `walkthrough/feature-rows.json` and
  `walkthrough/features.schema.json`: `try_or_install`, `network_page`,
  `prerelease_page`, `eula_page`, `rst_page`, `wipe_or_free`,
  `recovery_key_screen`, `handoff_page`, `done_try_again`. The native ports
  (#448 to #451) report them; `features-gnome.json` says "no" for all nine.
  Every `features.json` carries the new rows and `docs/PARITY.md` is
  regenerated.

Contracts version: `2.3.0`
Contracts sha256: `502275d9ece17b9e24261177ae2367ac412dbbb137602c167f398cc8a6eb36e3`

## 2026-11-22: shared installer flow spec and Varlink client examples

- Added: `flow/screens.yaml`, the spec of 18 shared screens, with their ids,
  skip rules, Varlink calls, failure states, accessibility names, the test
  contract and the scenarios of the mock daemon (#442). `flow/README.md`
  explains it, and lists the gaps of each frontend.
- Added: `flow/installer-screens.proposed.yaml`, the proposed content of
  tunaOS `tests/installer-screens.yaml`. It keeps the six old ids as aliases.
- Added: `client/`, thin Varlink clients for Python, Go, Qt 6 C++ and Rust,
  and the size helper with `fixtures/sizes.json` (projectbluefin/utah#1437).
- No frontend uses any of this yet. The four native ports (#443 to #446)
  adopt it. The daemon API of fisherman#512 is not final.

Contracts version: `2.2.0`
Contracts sha256: `95e5fc88e43900d3dabf2c066a0d5c47c906647b820723381bd972efcdb95a3a`

## 2026-11-16: fisherman owns the encoding of the account password

- Changed: `recipe/fixtures/compliance.json` has a plain text account
  password, not a crypt(3) hash. All five frontends send `user.password`
  as the person typed it, and fisherman hashes it (#395). The Recipe
  compliance gate now checks that path. A frontend that hashes, trims or
  otherwise changes the password fails the gate.
- Changed: GNOME no longer hashes the password before it writes the
  recipe, and `bootc_installer/utils/sha512crypt.py` is gone. GNOME now
  acts like the other four: `fisherman validate` refuses a typed password
  that starts with `$` and is not a complete crypt setting.
- Changed: the E2E test credential of GNOME is plain text. `e2e/publish.py`
  has no crypt markers. This is CI tooling, not a contract file.

Contracts version: `2.1.0`
Contracts sha256: `296c129b036469bde537a6d623492c0a0b1e8c58107b652dc38b85a6c44c9a38`

## 2026-11-13: fisherman has no Windows data migration

- Removed: `recipe/fisherman-recipe.schema.json` has no `slurp` and no
  `slurpWallpapers`. Windows data migration belongs to wootc, and
  fisherman removed the feature (tuna-os/fisherman#476). fisherman now
  refuses a recipe with either key as `recipe_unknown_field`, so the
  schema cannot keep them. There is no deprecation period: no frontend
  sent either key. The fisherman pin moves to that change.
- Removed: `branding/copy-defaults.json` has no
  `validate_slurp_unsupported`. fisherman no longer has the
  `slurp_unsupported` code.
- Removed: Niri's `Recipe` struct does not pass `slurp` or
  `slurpWallpapers` through.

Contracts version: `2.0.0`
Contracts sha256: `f48d91a4e8741bfbbbd92acd74b7c5a286eeb5e020c0482043e35d088b11712e`
Recipe schema sha256: `406d95657b6f23c7f8261736416b513ec782a562e5994d245c4db8a3694e91b6`

## 2026-11-12: a recipe can bind the install to the confirmed plan

- Added: `recipe/fisherman-recipe.schema.json` has `planBinding`
  (`digest`, `readImage`), the `plan.binding` that
  `fisherman plan --json -` reports (tuna-os/fisherman#472). When it is
  set, fisherman plans the recipe again and refuses it (`plan_stale`) if
  the machine no longer gives that plan, and refuses a malformed digest
  (`plan_binding_invalid`). The fisherman pin moves to that change.
- Added: `python/bootc_shared/plan.py` copies `plan.binding` into the
  recipe as `planBinding` (`plan_binding`, `bind`), only when the plan has
  one: a fisherman without it gets no `planBinding`. GNOME uses it; KDE,
  COSMIC, Niri and XFCE do not yet. Niri's `Recipe` struct passes it
  through.
- Added: `branding/copy-defaults.json` has `validate_plan_stale` and
  `validate_plan_binding_invalid`, the failure-page lines for the two
  codes.
- Changed: `walkthrough/features-gnome.json` says that GNOME binds the
  recipe to the plan too.

Contracts version: `1.7.0`
Contracts sha256: `fc67e38f0a6dada53dff9bc07f9760945f990276e05a7e5b50ee0e3196d611c5`
Recipe schema sha256: `16f2dde2b1ad6601c254bd406988540ba2fea97774490f7ba434980785392ee5`

## 2026-11-12: the confirm page shows fisherman's install plan

- Added: `python/bootc_shared/plan.py`, the reader for
  `fisherman plan --json -` (tuna-os/fisherman#371): it parses the plan,
  makes the rows of the target disk and of each device that the install
  destroys, and copies the plan's `target.identity` into the recipe as
  `diskIdentity`. `fisherman_host.command` has the purpose `plan`
  (unprivileged, recipe on stdin). GNOME uses it; KDE, COSMIC, Niri and
  XFCE do not yet.
- Added: `branding/copy-defaults.json` has the `confirm_plan_*` lines
  (the group title, the target disk with `{model}`, `{size}` and
  `{serial}`, whether the install is bound to it, and one line for each
  effect: `wipe_disk`, `format`, `mkswap`).
- Added: `walkthrough/feature-rows.json` and `features.schema.json` have
  the row `install_plan`.

Contracts version: `1.6.0`
Contracts sha256: `a87e6fc61b9b8645426b5404af6691490824a2cf5f75861f0d5ff146b61e738e`

## 2026-11-12: a recipe can bind the install to the planned disk

- Added: `recipe/fisherman-recipe.schema.json` has `diskIdentity`
  (`serial`, `wwn`, `sizeBytes`), the identity that `fisherman plan --json -`
  reports for `disk` (tuna-os/fisherman#468). When it is set, fisherman
  refuses the recipe if the device has changed. The fisherman pin moves to
  that change.
- Added: `branding/copy-defaults.json` has `validate_disk_identity_mismatch`
  and `validate_disk_identity_invalid`, the failure-page lines for the two
  new codes.

Contracts version: `1.5.0`
Contracts sha256: `31494d7cf2ef1d47420dbd7150d3b8d3bee50bb66a14e0cf5c1215d5a8387b54`
Recipe schema sha256: `98a5890a1fb70f19fe967ff4b0f8edc2e4f3298beaa89060f8f3841224ca17fc`

## 2026-11-12: a stale frame is not evidence

- Changed: `walkthrough/parity_report.py` writes the `sha256` of each
  frame in `pages`. The consumer (`walkthrough/aggregate.py`) refuses a
  page when the frame in the artifact has a different `sha256`: the frame
  is not the frame that the emitter audited. A report without the key is
  not checked (#186).
- Changed: a page whose frame changed by `DIFF_PIXELS` (500) pixels or
  fewer from the frame before it is a stale grab. It cannot be the
  evidence for a screen. The emitter and the consumer read
  `transition_pixels`. A transition that ImageMagick did not measure is
  not checked.
- Fixed: `changed_pixels()` gives `None` when `compare` fails (a missing
  frame, two sizes). Before, an error was "0 pixels changed".
- All five frontends use the change through `write_report`, and no
  frontend changes. The committed captures in `docs/walkthrough/` pass.

Contracts version: `1.4.0`
Contracts sha256: `df4a8449bb41c7e8e3d8919ce685e5011daa0f31c9e18a8329b7e7d01e34feb1`

## 2026-11-12: a failure line for root_flags_failed

- Added: `branding/copy-defaults.json` has `validate_root_flags_failed`,
  the failure-page line for fisherman's new runtime failure code
  `root_flags_failed` (tuna-os/fisherman#450). The fisherman pin moves to
  that change. `tests/unit/test_failure_code_copy.py` now fails when a
  failure code in fisherman's `internal/progress/failure.go` has no
  `validate_<code>` line.

Contracts version: `1.3.0`
Contracts sha256: `e8238a884458836593fe4c3b525d9bddadc698c4d93cb21eb127dcd05cdb8c39`

## 2026-11-12: one recipe for the same choices

- Added: `recipe/fixtures/compliance.json`. Each case has the choices of a
  person (an image leaf of `catalog/fixtures/catalog.json`, the disk, the
  filesystem, LUKS, the account, the language, the keyboard layout, the
  time zone and the hostname) and the one recipe that every frontend must
  write for them. Its `normalise` table says which forms fisherman reads
  as absent (#226, #186).
- Added: `recipe/compliance.py`, the reference normaliser.
- All five frontends use the fixture: GNOME and XFCE in pytest, KDE in
  `test_backend`, COSMIC in `cargo test`, Niri in `go test`. The new
  `Recipe compliance` workflow runs the five tests, and `promote.yml`
  requires its last job.

Contracts version: `1.2.0`
Contracts sha256: `0da239e00a66d9720cdfc44dd2dc9f8d0c03815ce0206264def2ed5398171c4d`

## 2026-11-12: a strict walkthrough report has a meaning

- Changed: `walkthrough/parity_report.py` computes `strict` and `failures`.
  A required screen that no good frame shows is a failure: the frame is
  missing, is not a readable PNG, did not pass the pixel audit, or is a byte
  copy of another frame. The report has the new keys `failure_reasons`,
  `screen_outcomes` (`passed`, `failed`, `exempt`, `optional-missing`,
  `not-measured`) and `contract_digest`. The old keys stay (#186).
- Added: `screen_exemptions` in a feature manifest
  (`walkthrough/features.schema.json`): screen id to the reason. No frontend
  has an exemption.
- Changed: a PNG-only report from `walkthrough/report_from_pngs.py` is
  `strict: false` and `advisory: true`.
- Changed: `walkthrough/aggregate.py` checks each strict report again
  against its frames, and `--strict` exits 1 on a failure. A report with no
  `contract_digest` comes from an old emitter: the page labels it advisory.
  `walkthrough.yml` runs with `--strict`.
- Version 1.1.0 also covers the entry below, which adds fields to the
  `error` event (#370). One minor version covers both additions.

Contracts version: `1.1.0`
Contracts sha256: `57aa1fd377bd3b1d8f07f1b5c82f918ae8c3190eba91e8e68813f9ff8cecb15c`

## 2026-11-12: the step, the disk and the cleanup of a failure

- Changed: `progress/error-cases.json`. A parser now keeps `step_id`,
  `disk_changed` and `cleanup` of the `error` event as well as `message`,
  `code` and `field` (tuna-os/fisherman#449). Each case has the failure
  page's `lines`. Six new cases are fisherman's own events, and three
  have parts of the wrong type. The Python, C++, Rust and JavaScript
  parsers read the file.
- Added: `bootc_shared.progress.failure_lines()`. The failure page says
  whether the disk changed, and when the cleanup failed or did not end in
  time. A part that fisherman did not send adds no line.
- Added: four copy keys in `branding/copy-defaults.json`:
  `done_failed_disk_unchanged`, `done_failed_disk_changed`,
  `done_failed_cleanup_failed` and `done_failed_cleanup_timed_out`.

## 2026-11-12: the contracts have a version

- Added: `VERSION`, the version of the contracts. It starts at `1.0.0`, the
  state of the contracts on this date. README.md ("How a contract changes")
  has the rule: which files are contract files, and which change increases
  which part. `ci/contract_version.py` computes the digest, and
  `tests/unit/test_shared_contract_docs.py` fails when a contract file
  changes with no new entry and no greater version (#226).

Contracts version: `1.0.0`
Contracts sha256: `ac5c1a4b3c17fd0aaa71ec359c157f8cbe8564f77b891b8bddd91805c2a5f9eb`

## 2026-11-12: fisherman `b5b9250`, the image and runtime failure codes

- Changed: the fisherman pin moves to `b5b9250`. Before the disk is touched,
  it refuses an image that the registry does not have, refuses, or cannot
  reach, one for another architecture, and an image that is not bootc
  (tuna-os/fisherman#448). Every `error` event now has a `code`, one of 19
  failure codes, plus `step_id`, `disk_changed` and `cleanup`
  (tuna-os/fisherman#449). The parsers ignore the new fields.
- Added: 27 `validate_<code>` lines in `branding/copy-defaults.json`: the
  seven `image_*` codes, `selinux_workaround_unavailable` and the 19 failure
  codes. The done page reads them through the same key as a validate code.

## 2026-11-12: each frontend ships a translation

- Added: `i18n/catalogs.py`. The script writes the catalog of a language
  for KDE, Niri, XFCE and COSMIC. A translation comes from the catalog, then
  from the same English text in `po/<lang>.po` of GNOME (translated, not
  fuzzy). `--check` fails on a stale catalog or a lost placeholder, and
  `tests/unit/test_frontend_translation_catalogs.py` runs it (#300).
- Added: a French catalog in each frontend. Each frontend builds, installs
  and loads it, and a test in each frontend translates a known string
  with it.

## 2026-11-12: fisherman `0c370b6`, two validate codes, one account default

- Changed: the fisherman pin moves to `0c370b6`. It refuses a bad `image`
  or `targetImgref` before the disk is wiped, with the codes `image_invalid`
  and `target_imgref_invalid` (tuna-os/fisherman#445), and its catalog
  resolver defaults `needs_user_creation` to true, as this contract does
  (tuna-os/fisherman#446, #288).
- Added: `validate_image_invalid` and `validate_target_imgref_invalid`
  lines in `branding/copy-defaults.json`.

## 2026-11-12: the leaf of the live image

- Added: `catalog/fixtures/expected.json` has `live_image`. Each case is a
  `live.live_image` of the probe, the leaf that it names (or `null`) and
  the account flag. The cases include each `nvidia_imgref` of the
  fixture, an unknown image and an empty reference. The catalog test of
  each of the five frontends reads them (#288).
- Changed: `catalog/resolve.py` `find()` finds a leaf by its
  `nvidia_imgref` when no leaf has the reference as `imgref`. The Python
  reader, COSMIC and Niri did this already. KDE did not. Live media
  can hold only the NVIDIA image. There, KDE asked for an account that
  the image does not need, and lost the layout of the leaf. KDE now finds
  the leaf.
- Changed: `catalog/README.md` replaces the old list of the changes that
  each frontend had to make with the test of each frontend.

## 2026-11-12: a translation template for each frontend

- Added: `i18n/templates.py` and `i18n/README.md`. The script writes the
  translation templates of KDE and Niri (Qt `.ts`), XFCE (gettext `.pot`)
  and COSMIC (its JSON catalog) from the sources. `--check` fails when a
  template is out of date, and
  `tests/unit/test_frontend_translation_templates.py` runs it (#300).
- Added: "Languages" in `branding/README.md`. Branding copy is not in a
  translation catalog; a product writes its copy in its own language
  (#311).

## 2026-11-12: the progress of the copy of this computer's system, and one outcome rule

- Added: `progress/source-reuse-cases.json`, written by
  `progress/generate-fraction-cases.py`. It pins what a parser keeps of
  fisherman's `source_reuse` events, the lines of the progress page and
  the cancel question during the copy. Most events are fisherman's own
  lines from its `internal/reuse` tests. The first case is the example of
  `JSON-PROGRESS-FORMAT.md`, and a test holds it to the pinned document.
  The case `cancelled_copy` is a cancel during the copy. Each parser reads
  the file (#267).
- Added: `bootc_shared.progress.source_reuse_of()`, `source_reuse_lines()`,
  `source_reuse_text()` and `copy_cancel()`. GNOME and XFCE call them. KDE,
  COSMIC and Niri port them.
- Added: copy keys `progress_reuse_<phase>`, `progress_reuse_failed_<code>`
  for each code of a failed copy, `progress_reuse_failed_unknown`,
  `progress_reuse_released_<reason>`, `progress_reuse_unreadable` and
  `progress_reuse_cancel`. Each frontend renders them.
- Changed: `progress/outcome-cases.json` has the rule for an exit code
  after a confirmed cancel. Only 130 or a signal is a cancel. Another
  non-zero exit code is a failure. COSMIC had this rule. GNOME, KDE, Niri
  and XFCE now follow it. New cases: `exit_1_after_a_confirmed_cancel`,
  `a_cancelled_copy` and `a_failed_copy_after_a_confirmed_cancel`.

## 2026-11-12: the receipt event, and installs from the bootc storage of this computer

- Added: the recipe field `sourceReuse` (`store`, `digest`, `platform`)
  and the `experimental` entry `bootc_store_reuse`
  (tuna-os/fisherman#384, #443). With `sourceReuse`, the recipe must also
  have `bootc_store_reuse` in `experimental`, an empty `image` and a
  `targetImgref`.
- Added: `progress/receipt-cases.json`, written by
  `progress/generate-fraction-cases.py`. It pins what a parser keeps of the
  `receipt` event (tuna-os/fisherman#441) and the lines of the done page.
  Its first six cases are fisherman's own events. Each parser reads it
  (#269).
- Added: `progress/outcome-cases.json`. It pins how an install ended. The
  exit code decides, never a `complete` event. GNOME and XFCE call the new
  `bootc_shared.progress.install_outcome()`. KDE, COSMIC and Niri test
  their rule against the file.
- Added: `probe/source-reuse-cases.json` and two `frontend-reuse-*`
  inventories in `probe/fixtures/bootc-store/`.
  `probe/generate-source-check-cases.py` writes the case file. The cases
  pin the item that a frontend offers as a second install source. They also
  pin the recipe after the pick. Each frontend reads them (#267).
- Added: copy keys `done_receipt_<state>`, `done_receipt_reason_<reason>`,
  `source_reuse_title`, `source_reuse_download`,
  `source_reuse_download_detail`, `source_reuse_local`,
  `source_reuse_local_detail`, `source_reuse_install_from`, and the 26
  `validate_source_reuse_<code>` lines. Each frontend renders them.
- Changed: `done_verification` says only that nothing checked the new
  system. The receipt line says what the install set up for the check.
- The fisherman pin moved to `cddfa7b` (tuna-os/fisherman#441, #443).

Recipe schema sha256: `da4ed42217d25a9ab9e6402d9ac82827e5fee8d5d5e2eef84940111d8574826a`

## 2026-11-11: probe, the check of the selected image and this computer's bootc storage; completion

- Added: `probe/capabilities-cases.json`, `probe/bootc-store-cases.json`,
  the fixtures in `probe/fixtures/capabilities/` and
  `probe/fixtures/bootc-store/`, and `probe/generate-source-check-cases.py`.
  They hold the readers of the `capabilities` (tuna-os/fisherman#383) and
  `bootc_store` (tuna-os/fisherman#384) objects of `fisherman probe
  --json`. All five frontends use them: GNOME and XFCE through
  `bootc_shared.source_check`, KDE, COSMIC and Niri through a port (#266,
  #267).
- Added: `completion/`, with `verification-cases.json`, its fixtures and
  the readers of a `fisherman verify --json` result
  (tuna-os/fisherman#385). All five frontends have a reader. No page reads
  a result yet (#269).
- Added: copy keys `done_verification`, `source_install_from`,
  `source_update_ref`, `source_live_host`, `source_check_<state>`,
  `source_check_reason_<reason>`, `source_check_default_<name>`,
  `bootc_store_listed` and `bootc_store_kind_<kind>`, and the placeholder
  `{value}`. All five frontends render them.
- The fisherman pin moved to `ae82391` (tuna-os/fisherman#436, #437,
  #438). `tests/unit/test_shared_source_check.py` holds each copied fixture
  to fisherman's golden file.
- Changed: `probe/fixtures/laptop.json` is fisherman's new golden output,
  with `capabilities` and `bootc_store`. `container.json`, `vm.json`,
  `pure-live-oci.json` and the answer of the e2e shim got the two objects
  too: a host without bootc for the container and the shim, the laptop's
  for the two live fixtures. A plain probe selects no source.

## 2026-11-10: fixtures for rules that drifted; one E2E and one capture catalog

- Added: `progress/error-cases.json`. It pins the `error` event: a parser
  keeps the last one as `message`, `code` and `field`, and the bar does not
  move. The Python parser already did this. KDE, COSMIC and Niri now keep
  the event too, and their tests read the file.
- Added: `network/targets.json` and `network/README.md`. They pin the
  network check. They give the targets for an image reference, in order.
  They also give the timeout (5 s) and the two variables that stop the
  check. The five frontends
  had four different rules; the commit message lists each change.
- Added: `probe/fixtures/pci/`. PCI sysfs trees and the NVIDIA answer for
  each. No rule changed.
- Added: `override` in `catalog/fixtures/expected.json`, for
  `FISHERMAN_IMAGES_PATH`. COSMIC reads the variable again. KDE now goes on
  with the search path when the file is missing or broken.
- Added: `e2e/catalog.json`, the one catalog of the five E2E drivers, and
  `walkthrough/capture-catalog.json`, the one catalog of the capture
  harnesses. The capture catalog names no real product.

## 2026-11-10: branding copy, the ZFS label

- Added: `filesystem_zfs_label`, "ZFS (experimental)": the name of ZFS in
  the filesystem picker and on the confirm page. fisherman accepts ZFS
  only with `"experimental": ["zfs"]` in the recipe. GNOME, XFCE, COSMIC
  and Niri show it; KDE offers no ZFS.

## 2026-11-10: branding copy, the validate codes of fisherman `7f9021b`

- Added: `validate_<code>` lines for the new codes of `fisherman validate`:
  `var_disk_encryption_unsupported`, `var_disk_unsupported_composefs`,
  `custom_mount_target_duplicate`, `custom_mount_partition_duplicate`,
  `custom_mount_not_persistable`, `zfs_experimental`,
  `experimental_unsupported`, `locale_invalid`, `keyboard_layout_required`,
  `keyboard_layout_invalid`, `keyboard_variant_invalid`,
  `keyboard_model_invalid`, `timezone_invalid` and
  `kept_filesystem_unusable`. A frontend with no line for a code shows
  fisherman's `message`, as before.

## 2026-11-10: recipe schema, the fields of fisherman `7f9021b`, and closed objects

The fisherman pin moved to `7f9021b` (tuna-os/fisherman#429, #432, #433,
#434, #435). That fisherman refuses a key that it does not know
(`recipe_unknown_field`).

- Added: `extras`, with `printServices`, `oemSetup`, `audioNames` and
  `bootSplash`. A frontend copies the object from the catalog leaf
  (`catalog/README.md`).
- Added: `experimental`, a list that accepts `zfs`. A recipe with
  `filesystem` `zfs` on the automatic layout must have it.
- Added: `locale`, `keyboard` (`layout`, `variant`, `model`) and `timezone`,
  with fisherman's patterns.
- Added: `copyNetworkProfiles`, `copyBluetoothPairings` and `setBootNext`.
  A frontend leaves them out. fisherman then applies its rule for live
  media.
- Changed: each object has `additionalProperties: false`. A recipe that has
  an unknown key was valid before. It is not valid now, because fisherman
  refuses it.
- Changed: the description of `flatpaks`. No key copies the Flatpaks of the
  host. `[]` copies none. A list with entries copies all of them.

Recipe schema sha256: `55a4169f5661764ccdc4e385b561b45328f4f39d3b5ed62b557cbea0dc455245`

## 2026-11-10: data files, COSMIC reads `shared/`; the key out of Niri's log

- Removed: COSMIC's copies of `branding/copy-defaults.json`,
  `recipe/encryption-choices.json` and `account/groups.json`. Its `build.rs`
  takes them from `shared/`. Niri keeps its copies; `go generate ./...`
  refreshes them. No contract changed.
- COSMIC's and Niri's `install.log` and Copy log now follow
  `progress/recovery-key-cases.json`, and their tests read it (#337).

## 2026-11-10: data files, KDE reads `shared/`

- Removed: KDE's copies of `recipe/fisherman-recipe.schema.json` (no code
  read it), `branding/copy-defaults.json`, `recipe/encryption-choices.json`
  and `account/groups.json`. The KDE build compiles the three data files
  in from `shared/`. No contract changed. A schema change no longer has a
  KDE copy to follow.

## 2026-11-10: progress, the recovery key in a log

- Added: `progress/recovery-key-cases.json` and
  `progress/recovery-key-transcript.ndjson`. They pin the redacted form of
  the `recovery_key` event in a log file and in a copy of the log
  (`progress/README.md`, "Recovery key in a log"; #337).
- GNOME and KDE test against them. XFCE, Niri and COSMIC keep a log file
  and do not yet.

## 2026-11-10: GNOME and XFCE share the catalog reader, the fisherman command and the log redaction

- Added: `python/bootc_shared/catalog.py`, `hardware.py`, `network.py`,
  `fisherman_host.py` and `redact.py`, and `logo_source` in `branding.py`.
  GNOME and XFCE had each written this logic; the two use these modules now.
- Added: `catalog/README.md` documents `FISHERMAN_IMAGES_PATH`, the catalog
  file that is tried first. GNOME reads it now. COSMIC does not read it.
- Changed, XFCE: the install log, the log pane and the log tail do not have
  the recovery key (#337). A catalog field of the wrong type gets its
  default. The stage of fisherman refuses a `HOME` that is not the user's
  own.
- Changed, GNOME: the install on live media outside a Flatpak runs
  `sudo -n`, as the other four frontends do. The connection check probes
  the registry of the selected image first. The NVIDIA image of a leaf
  finds that leaf. A path in the install command is quoted with
  `shlex.quote`.
- Changed, both: an empty `VANILLA_SKIP_CONN_CHECK` or
  `TUNA_INSTALLER_SKIP_CONN_CHECK`, or the value `0`, does not turn the
  connection check off. Each frontend reads the two names.

## 2026-11-10: one Python package, `python/bootc_shared`

- Changed: the Python code of five contracts moved to one package.
  `probe/fisherman_probe.py` is now `python/bootc_shared/probe.py`,
  `recipe/fisherman_validate.py` is `validate.py`,
  `progress/progress_parser.py` is `progress.py`, `readiness/readiness.py`
  is `readiness.py`, and `branding/branding.py` is `branding.py`. The
  module `account.py` is new and reads `account/groups.json`.
- Removed: the copies of those files in the GNOME and XFCE trees, and the
  tests that compared the copies. The two frontends import the package.
  `branding.py` reads `branding/copy-defaults.json`, and has no embedded
  copy of it.
- Not changed: the data files, the fixtures and the behaviour. KDE, COSMIC
  and Niri read the same paths as before. Their source comments that name
  `shared/progress/progress_parser.py` now name a file that moved.

## 2026-11-10: recipe schema, `override` and `unifiedStorage`

- Added: `override`, a list that accepts `too_small` and `uefi`. It names
  the target checks that the caller accepts as failed. The fisherman with
  the target checks reads it (tuna-os/fisherman#429). An older fisherman
  ignores it, so no frontend writes it before the pin moves.
- Changed: the description of `unifiedStorage`. fisherman does not pass a
  bootc flag for it, and it refuses `true` (tuna-os/fisherman#366). A
  frontend leaves the field out. The type did not change.

Recipe schema sha256: `4b30f4bb1d4a81ed2ab5ba38725d3f69e2d97e55c4f233075be530c70fe534f5`

## 2026-11-10: this changelog starts

- `README.md` and this file are new. No contract changed.

## 2026-10-15: recipe schema, `distroID` and `brewTap` patterns

- Added: a `pattern` on `distroID` and on `brewTap`. They are fisherman's
  rules (`fisherman/docs/VALIDATE.md`). A recipe that fisherman accepted
  before is still valid.

Recipe schema sha256: `3d552eb5c2af5f4b5579ca24e6d5c48a596d3b05263825c904aaadb9bcde8c89`

## 2026-10-15: recipe schema, fisherman's validation rules

- Changed: `filesystem` accepts `xfs`, `ext4`, `btrfs` and `zfs`. Before,
  it accepted `xfs` and `btrfs`.
- Changed: `hostname` has a maximum length of 64 and takes labels with
  dots between them.
- Added: a `pattern` on `user.username`.
- Changed: the description of `additionalImageStores`. A frontend leaves
  the field out, and fisherman finds the stores on the host.

Recipe schema sha256: `e9e12d22676ba34688c7770bd8e6966cca1689b45962ea85ba3cc30a8fdbed50`

## 2026-10-09: recipe schema moves to `shared/recipe/`

- Added: `recipe/fisherman-recipe.schema.json` as the canonical copy. The
  KDE frontend keeps a byte-identical copy.

Recipe schema sha256: `b39a60bdae9f5e0779fc7e794ef8f36bf90e3696f4495a90382ef5ce646f243c`
