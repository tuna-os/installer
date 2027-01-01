# Machines for the manual checks of the Rune installers

```bash
tests/rune-vm/vm.py xfce
```

opens a throwaway virtual machine: a TunaOS desktop with the Rune installer of the
commit that is checked out, Orca, and a Japanese input method. What to do in it is in
[docs/test-plans/rune-manual-checks-vm.md](../../docs/test-plans/rune-manual-checks-vm.md).
`--fresh` builds it again, for a newer commit. It keeps the machines in
`~/.cache/rune-vm/`, and an image of each in Podman (`localhost/rune-vm`).

## What the computer needs

An x86-64 Linux with `/dev/kvm`, Git, Python 3, Podman, `passt`, `mkfs.ext4` and a QEMU that
opens a window with 3D and plays sound. No command needs root.

| | Packages |
|---|---|
| Fedora | `podman passt e2fsprogs qemu-system-x86 qemu-ui-gtk qemu-ui-opengl qemu-audio-pa qemu-device-display-virtio-vga-gl` |
| Ubuntu, Debian | `podman passt e2fsprogs qemu-system-x86 qemu-system-gui qemu-system-modules-opengl` |
| Arch | `podman passt e2fsprogs qemu-desktop` |

If the window stays black, use `--no-gl`. Niri doesn't start without 3D.

## How it works

| File | What |
|---|---|
| `Containerfile` | Builds the installer and `fishermand`, and puts them on `bonito` (`marlin` for Pantheon) |
| `set-up.sh` | Orca, the input method, the account `tester`, and no first-boot assistants |
| `try` | The command in the machine that starts the installer against `fishermand --mock` |
| `vm.py` | Builds the image, copies it to a disk file and starts that with the image's own kernel |
| `self-check` | For CI: the desktop comes up, and the installer opens and stays open |

There is no boot loader, no bootc and no SELinux in the machine, so it says nothing
about those. The disk file is opened as a snapshot: nothing that is done in the machine
is kept.

The QR code of the phone form names the address of the machine. `passt` therefore gives
the machine the address of this computer, and passes port 8443 on.

[`rune-vm.yml`](../../.github/workflows/rune-vm.yml) starts all six for a pull request
that changes this folder. It ticks no box of #780.
