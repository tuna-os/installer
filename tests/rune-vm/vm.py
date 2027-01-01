#!/usr/bin/env python3
"""Opens a throwaway virtual machine: a TunaOS desktop with its Rune installer.

    tests/rune-vm/vm.py DESKTOP            build what is missing, then open it
    tests/rune-vm/vm.py DESKTOP --fresh    start again from the latest commit here
    tests/rune-vm/vm.py DESKTOP --check    for CI: no window, pictures in --out

DESKTOP is gnome, kde, cosmic, niri, xfce or pantheon. It needs no root. What is
built is the commit that is checked out, without uncommitted changes. README.md
has what the computer needs, and docs/test-plans/rune-manual-checks-vm.md what to
do in the machine.
"""
import argparse
import array
import contextlib
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
import wave
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
BASES = {
    "gnome": "ghcr.io/tuna-os/bonito:gnome",
    "kde": "ghcr.io/tuna-os/bonito:kde",
    "cosmic": "ghcr.io/tuna-os/bonito:cosmic",
    "niri": "ghcr.io/tuna-os/bonito:niri",
    "xfce": "ghcr.io/tuna-os/bonito:xfce",
    # Bonito has no Pantheon.
    "pantheon": "ghcr.io/tuna-os/marlin:pantheon",
}
PHONE_PORT = 8443
CHECK_MINUTES = 30
CHECK_VNC = 7
# Runs in the user namespace of podman, where the owners of the files are right.
# The machine starts this disk with the kernel of the image, without a boot loader.
MAKE_DISK = r"""
set -eu
tree=$(podman image mount "$1")
for modules in "$tree"/usr/lib/modules/*/; do
    [ -f "$modules/vmlinuz" ] && [ -f "$modules/initramfs.img" ] || continue
    cp "$modules/vmlinuz" "$2/vmlinuz"
    cp "$modules/initramfs.img" "$2/initramfs.img"
done
chmod 0644 "$2/vmlinuz" "$2/initramfs.img"
truncate -s 40G "$2/disk.part"
mkfs.ext4 -q -F -L rune-vm -d "$tree" "$2/disk.part"
podman image unmount "$1" >/dev/null
"""


def run(*command, **more):
    return subprocess.run([str(part) for part in command], check=True, **more)


def git(*command, where=REPO):
    return run("git", "-C", where, *command, capture_output=True, text=True).stdout.strip()


def find_qemu():
    for name in ("qemu-system-x86_64", "qemu-kvm", "/usr/libexec/qemu-kvm"):
        if found := shutil.which(name):
            return found
    sys.exit("QEMU is missing. README.md says which packages to install.")


def build_image(desktop, image, commit):
    """The image, from what git has of this commit."""
    run("git", "-C", REPO, "submodule", "update", "--init", "--recursive", "fisherman")
    with tempfile.TemporaryDirectory(prefix="rune-vm-") as context:
        for where, prefix in ((REPO, ""), (REPO / "fisherman", "fisherman/")):
            archive = subprocess.Popen(
                ["git", "-C", str(where), "archive", f"--prefix={prefix}", "HEAD"],
                stdout=subprocess.PIPE)
            run("tar", "-x", "-C", context, stdin=archive.stdout)
            if archive.wait():
                sys.exit("git archive failed")
        run("podman", "build", "--pull=newer", "-t", image,
            "-f", Path(context) / "tests/rune-vm/Containerfile",
            "--build-arg", f"BASE={BASES[desktop]}", "--build-arg", f"DESKTOP={desktop}",
            "--build-arg", f"COMMIT={commit}", context)


def make_disk(image, folder):
    enter = [] if os.geteuid() == 0 else ["podman", "unshare"]
    path = os.pathsep.join([os.environ["PATH"], "/usr/sbin", "/sbin"])
    run(*enter, "sh", "-c", MAKE_DISK, "sh", image, folder, env=os.environ | {"PATH": path})
    (folder / "disk.part").rename(folder / "disk.img")


def address():
    """This computer's address on its network."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
        probe.connect(("192.0.2.1", 9))  # It sends nothing.
        return probe.getsockname()[0]


@contextlib.contextmanager
def network():
    """Yields the end of a wire to passt, which gives the machine this computer's own address.

    The QR code of the phone form names the address of the machine, so that must be one
    which a phone can reach. QEMU's own network can't do it: a machine in the same network
    as the phone asks there for the phone, and nobody answers.

    The wire has no name in the file system: with the kernel 7.0, AppArmor of Ubuntu 24.04
    lets passt make a socket in /tmp, but no packet passes through it.
    """
    if not shutil.which("passt"):
        sys.exit("passt is missing. README.md says which packages to install.")
    ours, theirs = socket.socketpair()
    process = subprocess.Popen(["passt", "--foreground", "--quiet", "--fd", str(theirs.fileno()),
                                "--tcp-ports", str(PHONE_PORT), "--udp-ports", "none"],
                               pass_fds=[theirs.fileno()])
    theirs.close()
    try:
        time.sleep(1)
        if process.poll() is not None:
            sys.exit(f"passt didn't start. Is port {PHONE_PORT} taken, by another machine?")
        ours.set_inheritable(True)  # QEMU takes it: it starts with close_fds=False.
        yield ours.fileno()
    finally:
        ours.close()
        process.terminate()
        process.wait()


def machine(folder, wire, check, gl):
    """The command that opens the machine. Its disk forgets what was done in it."""
    kvm = os.access("/dev/kvm", os.R_OK | os.W_OK)
    if not kvm:
        print("This user can't use /dev/kvm, so the machine will be very slow.", file=sys.stderr)
    words = "root=/dev/vda rw selinux=0 audit=0 systemd.hostname=rune-vm console=tty0"
    command = [
        find_qemu(), "-machine", "q35", "-m", "6144", "-smp", "4",
        *(["-accel", "kvm", "-cpu", "host"] if kvm else ["-cpu", "max"]),
        "-drive", f"file={folder / 'disk.img'},format=raw,if=virtio,snapshot=on",
        "-kernel", folder / "vmlinuz", "-initrd", folder / "initramfs.img",
        "-append", words + (" console=ttyS0 rune-vm.check" if check else ""),
        "-device", "qemu-xhci", "-device", "usb-tablet",
        "-netdev", f"stream,id=net,server=off,addr.type=fd,addr.str={wire}",
        "-device", "virtio-net-pci,netdev=net",
    ]
    if check:
        command += ["-display", "egl-headless" if gl else "none"]
    else:
        command += ["-display", f"gtk,gl={'on' if gl else 'off'},zoom-to-fit=off",
                    "-audiodev", "pa,id=sound"]
    # At 200 % the desktops need more than the usual 1280x800.
    size = ",xres=1920,yres=1200" if check else ""
    return command + ["-device", "intel-hda", "-device", "hda-duplex,audiodev=sound",
                      "-vga", "none", "-device", ("virtio-vga-gl" if gl else "virtio-vga") + size]


def picture(path):
    """What the machine shows. QEMU's own screendump has nothing to show with GL on."""
    subprocess.run(["gvnccapture", f"127.0.0.1:{CHECK_VNC}", str(path)], check=False, timeout=60)


def port_answers():
    """Whether the phone form's port in the machine answers on this computer's address."""
    link = f"http://{address()}:{PHONE_PORT}/"
    try:
        # The address that the installer would show is in the answer.
        with urllib.request.urlopen(link, timeout=10) as answer:
            said = answer.read().decode().strip()
    except OSError as error:
        said = str(error)
    print(f"{link} says: {said}")
    return said == address()


def use_phone(out):
    """Reads the QR code off the machine's screen and sends its form. Whether all went well."""
    read = subprocess.run(["zbarimg", "--quiet", "--raw", str(out / "phone-code.png")],
                          check=False, capture_output=True, text=True)
    link = read.stdout.strip()
    good = link.startswith(f"https://{address()}:{PHONE_PORT}/")
    print(f"{'ok' if good else 'FAIL'}: phone: the code can be read off the screen"
          + ("" if good else f": {link.split('?')[0]!r}"), flush=True)
    script = Path(__file__).with_name("phone.mjs")
    return good and subprocess.run(["node", script, link, out], check=False,
                                   timeout=120).returncode == 0


def heard(path):
    """Whether the machine made a sound. Nobody can tell from this what it was."""
    with wave.open(str(path)) as sound:
        loudest = max((abs(sample) for sample in
                       array.array("h", sound.readframes(sound.getnframes()))), default=0)
    print(f"{'ok' if loudest > 1000 else 'FAIL'}: the voice makes a sound: {loudest} of 32767")
    return loudest > 1000


def check(command, out):
    """Starts the machine without a window and waits for what its self-check says."""
    out.mkdir(parents=True, exist_ok=True)
    log = out / "console.log"
    process = subprocess.Popen([*map(str, command), "-serial", f"file:{log}",
                                "-vnc", f"127.0.0.1:{CHECK_VNC}", "-audiodev",
                                f"wav,id=sound,path={out / 'sound.wav'},"
                                "out.frequency=16000,out.channels=1"], close_fds=False)
    until, seen, result, good = time.monotonic() + CHECK_MINUTES * 60, 0, None, True
    while process.poll() is None and time.monotonic() < until and result is None:
        time.sleep(1)
        # Only whole lines: the last piece is one that is still being written.
        lines = log.read_text(errors="replace").split("\n")[:-1] if log.exists() else []
        for line in lines[seen:]:
            _, found, said = line.partition("rune-vm-check: ")
            said = said.strip()
            if not found:
                continue
            print(said, flush=True)
            if said.startswith("screen: "):
                picture(out / f"{said.split()[1]}.png")
            elif said == "port: open":
                port = port_answers()
                print(f"{'ok' if port else 'FAIL'}: the port for the phone", flush=True)
                good = good and port
            elif said == "phone: scan":
                good = use_phone(out) and good
            elif said.startswith("done "):
                result = said == "done 0"
        seen = len(lines)
    if result is None and process.poll() is None:
        picture(out / "stuck.png")
    process.terminate()
    process.wait()
    return bool(heard(out / "sound.wav") and result and good)


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("desktop", choices=BASES)
    parser.add_argument("--fresh", action="store_true", help="build the machine again")
    parser.add_argument("--no-gl", action="store_true",
                        help="if the window stays black (Niri needs it on)")
    parser.add_argument("--check", action="store_true", help="for CI")
    parser.add_argument("--out", type=Path, default=Path("rune-vm-check"))
    asked = parser.parse_args()

    cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache")
    folder = cache / "rune-vm" / asked.desktop
    folder.mkdir(parents=True, exist_ok=True)
    commit = git("rev-parse", "--short", "HEAD")
    about, image = folder / "commit", f"localhost/rune-vm:{asked.desktop}"
    if asked.fresh or not (folder / "disk.img").exists():
        find_qemu()
        build_image(asked.desktop, image, commit)
        make_disk(image, folder)
        about.write_text(commit)
    elif about.read_text() != commit:
        print(f"This machine has commit {about.read_text()}, not {commit}. --fresh builds it again.")

    with network() as wire:
        command = machine(folder, wire, asked.check, not asked.no_gl)
        if asked.check:
            sys.exit(0 if check(command, asked.out.resolve()) else 1)
        print("The account is tester, with the password tester. Closing the window forgets all.")
        run(*command, close_fds=False)


if __name__ == "__main__":
    main()
