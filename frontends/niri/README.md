> **Part of the [bootc-installer monorepo](../../README.md).** This tree was
> `tuna-os/tuna-installer-niri` until 2026-09-17 and was imported with its history. CI for it
> lives in the root `.github/workflows/` (`screenshots-niri.yml`,
> `publish-flatpak.yml`); releases follow [`docs/RELEASE.md`](../../docs/RELEASE.md).

# TunaOS Niri Installer — Quickshell + Go installer

<p align="center">
  <img src="docs/screenshots/walkthrough.gif" alt="The TunaOS niri installer, screen by screen" width="640">
</p>

<p align="center">
  <em>Rendered in CI from the real QML — see the <a href="docs/gui-walkthrough.md">walkthrough</a>.</em>
</p>


**Quickshell/QML + Go** installer for TunaOS, modeled on [DankMaterialShell](https://github.com/AvengeMedia/DankMaterialShell)'s architecture. Runs on the Niri scrollable-tiling Wayland compositor.

## Architecture

```
tuna-installer-niri/
├── ui/                    # Quickshell QML wizard and theme
├── installer/             # Go backend, offline detection, readiness, and tests
├── flatpak/               # Flatpak manifest for the packaged installer
├── tests/                 # Headless GUI capture and parity-report tooling
├── docs/gui-walkthrough.md # CI-generated screen-by-screen walkthrough
└── DESIGN.md              # Interaction and visual design specification
```

## Build

### Go backend

```bash
cd installer
go build -o tuna-installer-niri .
./tuna-installer-niri discover-disks         # the disks `fisherman probe --json` offers
./tuna-installer-niri install < recipe.json  # pipes the recipe on to `fisherman -`
```

`install` reads the recipe as one JSON document on stdin, never from argv:
the recipe can hold the LUKS passphrase, and argv is world-readable in
`/proc/PID/cmdline`.

### QML frontend

Requires [Quickshell](https://quickshell.org/). From `frontends/niri`:

```bash
TUNA_BACKEND=$PWD/installer/tuna-installer-niri quickshell -p ui/installer.qml
```

Without `TUNA_BACKEND` the QML runs `tuna-installer-backend` from `PATH`.

## Workflow

1. **Welcome**: the first screen. An unmet RAM, CPU or UEFI requirement
   stops the wizard here. For RAM and CPU you can continue. For UEFI you
   can only power off or open the firmware setup.
2. **Session**: the keyboard (an XKB layout), the language and the time
   zone (`session-get`, `session-set`), and the network (`netcheck`).
   Continue waits until the settings of the session are read. A field that you
   change goes into the recipe (`keyboard.layout`, `locale`, `timezone`).
   On live media the wizard also applies it to the live session. A failure
   there is a warning, and the wizard continues. A field that you do not
   change installs the value of the live session. Off live media the wizard
   does not change this computer.

   **Layouts without Latin letters.** The wizard sets one layout, so on live
   media a choice such as `ru` can leave no way to type Latin letters, and a
   username must be lowercase Latin letters. To get them back, go **Back** to
   this step, choose a Latin layout with the mouse, and type the username.
   Then you can choose your layout again; the username stays. The installed
   system also gets only the layout that you choose. Type the passphrase and
   the password with that layout, or you possibly cannot type them after the
   installation. Whether the live session follows the choice depends on the
   niri configuration of the image; no test here runs under real niri.
3. **Source**: the live system, or one row for each leaf of the catalog.
   Offline images are first. Each row shows the product and the channel,
   and a search box filters the list. The wizard selects the image that
   `default_image` names in `branding.json`, then in the catalog. If no file
   names one, you must select a row. When the image needs a download and
   the network check fails, Continue stays off. The page then shows
   **Network settings** and **Recheck**.
4. **Disk**: the disks from `tuna-installer-niri discover-disks`, which
   prints the disks of `fisherman probe --json`
   (`../../shared/probe/README.md`).
5. **Encryption**: the LUKS and TPM choices, and the filesystem under
   Advanced. The filesystem list and its first value come from the image.
   A reveal button shows the passphrase.
6. **Account**: the first user. You type the password two times, and a
   reveal button shows the two fields. The wizard has no account step when
   the image sets `needs_user_creation` to `false`.
7. **Confirm**: the summary and the hostname field.
8. **Install**: the output of the backend, a **Copy log** button and the
   path of the log file. **Cancel** and the window close button ask first.
9. **Done**: one of three results: installed, cancelled or failed. An
   installed system shows the recovery key, the restart button, the power
   dialog and the tour slides of the image.

## The catalog

`tuna-installer-niri catalog` reads the image catalog and follows
`../../shared/catalog/README.md`. It tries these files in order:

1. `<etc>/bootc-installer/images.json`
2. `<etc>/tuna-installer/images.json`
3. `$XDG_CONFIG_HOME/bootc-installer/images.json`
4. the catalog in the package

`<etc>` is `/etc`. In a Flatpak it is `/run/host/etc`. A file that does not
parse does not stop the search. `FISHERMAN_IMAGES_PATH` puts one file in
front of the list for a test.

For each leaf the command prints the recipe keys for this computer:
`image`, `targetImgref`, `bootloader`, `composeFsBackend`, `flatpaks`,
`flatpakVarPath` and `imageType`. The QML copies them into the recipe. On a
computer with an NVIDIA GPU, a leaf with `nvidia_imgref` installs that
image. The backend never downloads a Flatpak list. For a list that it
cannot read offline it writes no `flatpaks` key.

## How the backend runs fisherman

`installer/offline.go` has the one function that finds fisherman:

| Where | Binary | Install command |
|---|---|---|
| Native | `/usr/local/bin/fisherman` | `pkexec` |
| Live media | `/usr/local/bin/fisherman` | `sudo -n` |
| Flatpak | `$XDG_CACHE_HOME/bootc-installer/fisherman` | `pkexec` on the host |

In a Flatpak the backend copies `/app/bin/fisherman` to that path. It then
asks the host for the SHA256 of the copy. If the host does not give the
same value, nothing runs. `probe`, `validate` and `install` all use this
binary.

The backend ends `install` with the exit code of fisherman. Code 130 is a
cancelled install.

## Backends

`TUNA_INSTALLER_BACKEND` selects the backend: `daemon` (`fishermand` over
Varlink), `legacy` (the `fisherman` CLI) or `auto`. `auto` is the default: it
uses the daemon when its socket is there. The rule, the aliases and the
socket variables are the same in each frontend:
[shared/backend](../../shared/backend/README.md).

## The account groups

The QML sends no groups. The backend writes the default list of
`../../shared/account/groups.json`, which `installer/groups.json` copies. An
ISO builder replaces the list with `user.groups` in
`<etc>/bootc-installer/recipe.json`.

## Translation

Each line of text is in `qsTr()`, or comes from a copy key of
`branding.json` through `root.text()`. `installer/i18n_test.go` fails on a string in `ui/*.qml` that
is in neither. The template is `i18n/tuna-installer-niri.ts`. After you
change a marked string, run `python3 ../../shared/i18n/templates.py niri`
and commit the template. Then run
`python3 ../../shared/i18n/catalogs.py fr niri` to update the French catalog
`i18n/tuna-installer-niri_fr.ts`.

Quickshell loads no catalog. `translations/` is a small QML module in C++
(`TunaInstaller.Translations`) that loads the `.qm` file for the locale and
retranslates the engine. `ui/i18n.js` creates it. The Flatpak builds the
module and the `.qm` files, and the launcher puts the module on
`QML_IMPORT_PATH`. Without the module the text stays English. Test it
with `cmake -S translations -B build -DBUILD_TESTING=ON`, then
`cmake --build build` and `ctest --test-dir build` (see
`../../shared/i18n/README.md`).

## Parity notes

- The phone companion is only in the GNOME frontend.
- The installed system gets the keyboard, language and time zone of the
  Session step: your change, else the value of the live session. A value
  that the session does not have keeps the default of the image. Off live
  media, `fishermand` gets the values of this computer in the same way. The
  recipe of the `fisherman` command gets only what you change, and the image
  keeps its defaults for the rest.

## DBus Integration

For tighter QML ↔ Go integration (future), expose the backend as a DBus service:

- Service: `org.tunaos.Installer`
- Object: `/org/tunaos/Installer`
- Methods: `DiscoverDisks()`, `StartInstall(disk, hostname)`, `PollOutput()`, `PollStatus()`

## License

GPL-3.0-only

## Offline installs

`tuna-installer-niri detect` prints the live image and the offline images
from the probe as JSON. On live media the Source step offers the system
that runs, with no download. It also marks each catalog row whose image is
offline. The recipe has no `additionalImageStores`: fisherman finds the
stores of the host.

## Testing

### Go Backend Unit Tests

```bash
cd installer
go test ./...
```

### Headless UI Screenshot Capture & Verification

The capture shows each page of the UI and tests it. It needs no Wayland compositor and no Quickshell:

```bash
pip install PyQt6
python3 tests/gui/capture-screens.py docs/screenshots
```

## Contributing

Please see [CONTRIBUTING.md](CONTRIBUTING.md) for development workflows, testing requirements, and guidelines.

## Development

```bash
cd installer && go build -o tuna-installer-backend .
TUNA_BACKEND=$PWD/tuna-installer-backend quickshell -p ../ui/installer.qml
```

## GPU screenshots

`screenshots-niri-gpu.yml` (dispatch only) runs the real niri and Quickshell
on a GPU render node against the mock fishermand and captures every page with
`grim`. The job starts a Fedora container with `podman run`.
`frontends/niri/tests/gpu/ci.sh` does the work in it: it installs the tools,
builds the binaries, calls `frontends/niri/tests/gpu/run.sh` and fails on an
all-black or uniform capture. The artifact `gui-screenshots-niri-gpu` has the
captures and the logs of weston, niri, Quickshell and fishermand.

The job needs the `tuna-iso-gpu` runner set. Its runner group and the
job-started hook allowlist (tuna-os/cluster#91) admit tuna-os/installer. Run
52480827971 (2026-12-29, post-PR #714) verified the full GPU capture from
Welcome through Done and confirmed that both rendering defects seen in run
52406189118 are fixed:

- **GPU and render path**: `weston` 15.0.2 headless GL renderer on
  `/dev/dri/renderD128` (AMD Radeon 8060S Graphics, `radeonsi`, Mesa 26.3.2),
  running `niri` 26.04 and `quickshell` against the mock `fishermand` (`happy`
  scenario). `ConfigureTarget`, `install`, `cryptenroll`, and `handoff` all
  reached the mock daemon cleanly, and `quickshell.log` had no QML warnings or
  unexpected exits.
- **Captured pages**: 14 distinct `1280x800` PNGs (`page-01.png` to
  `page-14.png`), with niri's "Important Hotkeys" overlay absent and no black,
  duplicate, or clipped frames:
  1. `page-01.png`: Welcome
  2. `page-02.png`: Session
  3. `page-03.png`: Source
  4. `page-04.png`–`page-05.png`: Disk (unselected, then NVMe selected)
  5. `page-06.png`: Encryption
  6. `page-07.png`–`page-08.png`: Account (empty, then filled)
  7. `page-09.png`: Confirm
  8. `page-10.png`: Installing (`Step 1 of 10`)
  9. `page-11.png`–`page-12.png`: Recovery key (unacknowledged, then acknowledged)
  10. `page-13.png`: Handoff (`Install finished`)
  11. `page-14.png`: Done
- **Verified fixes (PR #714)**: All symbol glyphs (`⬢` on Welcome `page-01.png`,
  `⚠` on Confirm `page-09.png`, and `✓` on Recovery key acknowledged
  `page-12.png` and Done `page-14.png`) now render cleanly without tofu boxes
  (`frontends/niri/tests/gpu/ci.sh` installs DejaVu and Noto Symbols fonts),
  and the Disk row focus ring on `page-05.png` renders intact along all four
  edges inside `ListView` bounds (`frontends/niri/ui/DListItem.qml`). All 14
  captures show clean layout, typography, and contrast.
- **Remaining caveats**: Keyboard, Language, and Timezone dropdowns on Session
  (`page-02.png`) are empty (and Timezone is omitted on Confirm `page-09.png`)
  in the container because `systemd`/`localectl`/`timedatectl` are not running;
  the window renders at niri's half-width tiled size because
  `frontends/niri/tests/gpu/run.sh` does not apply the live-image `window-rule`.

`frontends/niri/tests/gpu/run.sh` fails if any step stalls or fewer than 9
distinct pages are captured, and `frontends/niri/tests/gpu/ci.sh` fails on
uniform or consecutive duplicate frames. The seven-stage `bonito:niri` cell run
stays in the image-installer track (tuna-os/tunaos#5879).

## High contrast

Set `TUNA_HIGH_CONTRAST=1` before the installer starts, for example
`flatpak run --env=TUNA_HIGH_CONTRAST=1 org.tunaos.InstallerNiri`. The wizard
has no switch for it.

## Text size

Set `TUNA_TEXT_SCALE` before the installer starts to enlarge the text, for
example `flatpak run --env=TUNA_TEXT_SCALE=1.5 org.tunaos.InstallerNiri`. The
range is 1.0 to 2.0, and a value outside it is clamped. When the variable is
unset, empty, not a number, or zero or less, the scale is 1.0. Pages and dialogs
that no longer fit the window scroll. CI renders and checks the pages at 1.5.
The wizard has no switch for it.

## niri window rule

The window app-id is not set by the QML. quickshell 0.2.1, which the Flatpak
ships, rejects `//@ pragma AppId` ("Unrecognized pragma") and the installer
exits at start, so the line must not come back until the shipped quickshell
supports it. Check the real app-id on a live niri with `niri msg pick-window`
and match that in the rule below.

The installer opens as a plain 800x600 window. Put this rule in the niri
config of the live image. Do not edit a user's `config.kdl`.

```kdl
window-rule {
    match app-id=r#"^org\.tunaos\.InstallerNiri$"#
    open-maximized true
    min-width 480
}
```

The 480 px minimum is not checked on a real compositor yet.

## Flatpak

```bash
# The manifest builds fisherman from the submodule.
git -C ../.. submodule update --init fisherman
flatpak-builder --user --install --force-clean build flatpak/org.tunaos.InstallerNiri.json
flatpak run org.tunaos.InstallerNiri
```

