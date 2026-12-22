<div align="center">
    <img src="data/icons/hicolor/scalable/apps/org.bootcinstaller.Installer.svg" height="64">
    <h1>installer</h1>
    <p>Native installers for <a href="https://bootc-dev.github.io/bootc/">bootc</a> operating systems, one per desktop.<br>Six frontends, one screen flow, your brand.</p>
    <hr />
</div>

bootc-instalThis repository holds the graphical installers for tunaOS and other bootc images:
GNOME, KDE Plasma, COSMIC, Niri, XFCE and Pantheon.
Each one is a native app in its desktop's own toolkit, and all of them follow one screen flow.

The installers have two backends:

- **The image-based backend (new).** The live medium is a disk image that you write to a USB stick with `dd`.
  The installer copies that medium onto the target disk, so the installed system is the system you booted.
  The frontend talks to [`fishermand`](https://github.com/tuna-os/fisherman/blob/dev/docs/FISHERMAND.md) over Varlink, through systemd's installer interfaces:
  `io.systemd.SysInstall` for the disk, `io.systemd.CryptEnroll` for encryption, and `io.systemd.Shutdown` for the reboot.
  This is the design of [tunaOS ADR 0018](https://github.com/tuna-os/tunaOS/blob/main/docs/adr/0018-image-installer-suite-and-fisherman-retirement.md), shared with Project Bluefin's Utah and Dakota.
- **The recipe backend (legacy).** The frontend writes a JSON recipe to the [`fisherman`](https://github.com/tuna-os/fisherman) CLI, which runs `bootc install to-filesystem` from an OCI image.
  It stays for existing ISOs and for unattended installs until the image-based backend replaces it.

<p align="center">
  <img src="docs/screenshots/walkthrough.gif" alt="The GNOME installer, screen by screen" width="720">
</p>

## Who it is for

| You are | You get |
|---|---|
| The builder of a bootc image | An installer for your live medium. You set the name, the artwork, the text and the image catalog in `/etc/bootc-installer/`. You do not fork the code. Refer to [Customise the installer for your image](docs/guide/customising.md). |
| The maintainer of a desktop spin | A frontend in the toolkit of your desktop: GNOME, KDE Plasma, COSMIC, Niri, XFCE or Pantheon. All six follow the same screens and drive the same backends. |
| A person with a computer | The installer on the live medium of your distribution. You can also run it as a Flatpak on a Linux system that you have now. |
| An administrator | An unattended install from a JSON recipe (recipe backend). Refer to [Recipes and autoinstall](docs/guide/recipes.md). |

> [!WARNING]
> An install erases the disk that you select.
> Make a backup of your data before you start.
> The confirm screen shows the disk and the data that the install removes.

## Install

```bash
curl -Lo installer.flatpak \
  https://github.com/tuna-os/installer/releases/latest/download/org.bootcinstaller.Installer.flatpak \
  && sudo flatpak uninstall -y org.bootcinstaller.Installer org.bootcos.Installer 2>/dev/null; sudo flatpak install --bundle -y installer.flatpak
flatpak run org.bootcinstaller.Installer
```

This is the GNOME frontend. For the devel build and a tour of each screen, refer to [Install and use the installer](docs/guide/installing.md).
The other frontends build from `frontends/*/flatpak/` and ship on the tunaOS live media.

## Features

- **Two install paths.** Copy the live medium onto the disk (image-based backend), or install an OCI image with `bootc install` (recipe backend).
- **Two boot stacks.** systemd-boot with composefs for sealed images such as [Dakota](https://github.com/projectbluefin/dakota). GRUB2 for images such as Bluefin and Bazzite. The partition layout follows the boot stack.
- **Disk encryption.** LUKS2 with a passphrase, with the TPM2, or with the two together. For a TPM-only install, the installer shows a recovery key, as text and as a QR code, and holds the restart until you confirm it. The image-based backend always encrypts; it offers no unencrypted install.
- **Language, keyboard and time zone.** The image-based backend sets them on the new system (`ConfigureTarget`) and copies the live session's choices, accessibility settings included.
- **A user account**, when no first-boot tool on the image owns it. The account is an administrator.
- **A hardware check.** RAM, CPU, UEFI, TPM, Intel RST and the disks, with a clear reason for anything that does not qualify.
- **Offline install.** On live media, the installer uses what is on the medium and does not use the network.
- **Your brand.** A `branding.json` file sets the product name, the text and the artwork. The code has no product name.
- **Unattended install** (GNOME and XFCE, recipe backend). `--autoinstall` reads a JSON recipe and does not show the wizard.
- **A phone companion** (GNOME, COSMIC and XFCE). Scan a QR code and type your account data on a phone.

The frontends do not have all features yet, and some features have open defects.
[`docs/PARITY.md`](docs/PARITY.md) shows what each frontend does and links the issues.
On the image-based backend, the install still ends with a reboot: moving the live session onto the disk without one (btrfs migrate, soft-reboot) is not done yet.

## How it works

### The image-based backend

```
 frontend (wizard) ──Varlink──▶ fishermand (root) ──▶ disk
                    io.tunaos.Fisherman            systemd-repart, systemd-cryptenroll
                    io.systemd.SysInstall          copies the live medium,
                    io.systemd.CryptEnroll         configures the target
                    io.systemd.Shutdown
```

1. The frontend calls `Requirements` and `Probe` for the hardware gates and the disks, and `SysInstall.ListCandidateDevices` for the disks that can take the install.
2. It checks each field with `Validate` while you type, and sends the language, keyboard, time zone and account with `ConfigureTarget`.
3. `Install` streams progress events. The daemon partitions the disk, copies the medium onto it and configures the new system.
4. On an encrypted disk, `CryptEnroll` makes and enrolls the recovery key.
5. `Handoff` and `Shutdown` end the session: today a reboot.

The screens and the calls they make are in [`shared/flow/`](shared/flow/README.md) (`screens.yaml` is the spec).
Thin Varlink clients in Python, Go, Qt C++ and Rust are in [`shared/client/`](shared/client/README.md).
`fishermand --mock --scenario NAME` serves scripted answers and touches no disk; the frontends' tests and walkthroughs run against it.

On the tunaOS image-based media, GNOME, Tuna Desktop and Pantheon use [gnome-setup](https://gitlab.gnome.org/Teams/STF/setup) with tunaOS's patch series; KDE, COSMIC, Niri and XFCE use the frontends here.

### The recipe backend

```
 frontend (wizard)  ──recipe JSON on stdin──▶  fisherman (root)  ──▶  disk
        ▲                                            │
        └──────── progress as JSON lines ────────────┘
```

1. The frontend asks `fisherman probe --json` for the disks and the hardware.
2. The frontend checks each field with `fisherman validate` while you type.
3. The frontend writes the recipe to the standard input of fisherman. No file holds the recipe, because the recipe contains the passphrase and the password.
4. fisherman partitions the disk, encrypts it, runs `bootc install to-filesystem` and configures the new system.
5. The frontend shows the progress, then the recovery key and the restart button.

In a Flatpak, the frontend starts fisherman on the host with `flatpak-spawn --host pkexec`.
[How an install works](docs/guide/how-it-works.md) gives each step.

### Which backend a frontend uses

`BOOTC_INSTALLER_BACKEND` (or `--backend`) forces one: `daemon` or the legacy recipe path.
Without it, KDE, COSMIC and Niri use the daemon when its socket (`/run/fisherman/io.tunaos.Fisherman`) exists, and the recipe backend otherwise.
XFCE and Pantheon use the recipe backend unless you pass `--backend=daemon`.
The GNOME frontend in `bootc_installer/` uses the recipe backend only.



The [guidebook](docs/guide/README.md) has the full documentation:

| Page | Contents |
|---|---|
| [Install and use the installer](docs/guide/installing.md) | Production and devel builds, and the wizard screen by screen |
| [How an install works](docs/guide/how-it-works.md) | Boot stacks, the install steps, encryption and first boot |
| [Recipes and autoinstall](docs/guide/recipes.md) | Recipe examples, field reference and unattended install |
| [Customise the installer for your image](docs/guide/customising.md) | Your own catalog and defaults in `/etc/bootc-installer/`, and new catalog images |
| [Build, test and release](docs/guide/developing.md) | Build, demo mode, tests, screenshots and the release flow |

## Frontends

This repository holds all six frontends.
They share the screen flow, the Varlink clients, the recipe schema and the branding in [`shared/`](shared/).
CI renders all six frontends in [`docs/walkthrough/`](docs/walkthrough/README.md).

On a recipe-backend live ISO, each frontend starts fisherman on the host.
The file `/etc/bootc-installer/live-iso-mode` tells fisherman that the image is on the media.
fisherman then checks the image on the media before it reads a disk or uses the network.
[`docs/live-iso.md`](docs/live-iso.md) tells you how to build such an ISO.

fisherman is a git submodule.
Every Flatpak builds fisherman from that submodule, so the gitlink is the only pin.
The four frontend manifests use the shared module `shared/flatpak/fisherman.json`.
Renovate keeps the gitlink current.
To move it by hand, run `shared/ci/fisherman_pins.py`.

| Frontend | Path | Toolkit | Backends | Walkthrough |
|---|---|---|---|---|
| GNOME | `bootc_installer/` | GTK4 / libadwaita (Python) | recipe | [docs/gui-walkthrough.md](docs/gui-walkthrough.md) |
| KDE Plasma | `frontends/kde/` | Qt 6 / Kirigami | daemon (auto), recipe | [frontends/kde/docs/gui-walkthrough.md](frontends/kde/docs/gui-walkthrough.md) |
| COSMIC | `frontends/cosmic/` | libcosmic (Rust) | daemon (auto), recipe | [frontends/cosmic/docs/gui-walkthrough.md](frontends/cosmic/docs/gui-walkthrough.md) |
| Niri | `frontends/niri/` | Quickshell QML + Go | daemon (auto), recipe | [frontends/niri/docs/gui-walkthrough.md](frontends/niri/docs/gui-walkthrough.md) |
| XFCE | `frontends/xfce/` | GTK3 / PyGObject | recipe, daemon (`--backend=daemon`) | [frontends/xfce/docs/gui-walkthrough.md](frontends/xfce/docs/gui-walkthrough.md) |
| Pantheon | `frontends/pantheon/` | GTK4 / Granite 7 / PyGObject | recipe, daemon (`--backend=daemon`) | [frontends/pantheon/README.md](frontends/pantheon/README.md) |

CI moves a release from `dev` to `prod` when all checks pass: [`docs/RELEASE.md`](docs/RELEASE.md).
For the merge of the old repositories (this repository was `tuna-os/bootc-installer`), refer to [`docs/MIGRATION.md`](docs/MIGRATION.md).

## Contribute

Read the [contribution guide](CONTRIBUTING.md) and [Build, test and release](docs/guide/developing.md).
Open pull requests against `dev`.

<!-- hive-contribute-plea: donated-compute appeal, keep in sync across repos -->
## Contribute compute — no code needed

**[Donate time with your AI CLI](https://hub.tunaos.org/#contribute).**

Your machine runs one task at a time using your signed-in AI coding CLI.
The relay alternates between eligible **School** (OS) and **Reef** (apps)
hives after each task. If one hive has no work, the other can continue.

The guide covers prerequisites, verified `just` setup, credentials, provider
costs, and how to stop with Ctrl+C. Your subscription quota or API charges apply.
Never post account credentials or API keys in issues or pull requests.
