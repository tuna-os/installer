import hashlib
import logging
import os
import re

from bootc_shared import hardware
from bootc_shared import probe as fisherman_probe

logger = logging.getLogger("Installer::System")


# Firmware fills unset DMI strings with vendor placeholders. Taken literally
# they become the hostname: a KubeVirt guest reports product_name "None" and
# was offered "none-1378"; whitebox boards say "To Be Filled By O.E.M.".
_DMI_PLACEHOLDERS = frozenset({
    "", "none", "null", "n/a", "na", "unknown", "not specified",
    "not applicable", "default string", "system product name",
    "system manufacturer", "system serial number", "to be filled by o.e.m.",
    "to be filled by oem", "o.e.m.", "oem", "0", "0123456789",
})


def _read_dmi(field: str) -> str:
    """Read a DMI field from sysfs, returning empty string on failure.

    Firmware placeholder values ("None", "To Be Filled By O.E.M.", ...) read
    as empty, so callers fall back as if the field were absent.
    """
    try:
        with open(f"/sys/devices/virtual/dmi/id/{field}") as f:
            value = f.read().strip()
    except OSError:
        return ""
    return "" if value.lower() in _DMI_PLACEHOLDERS else value


def _sanitize_hostname_part(s: str) -> str:
    """Sanitize a string for use in a hostname: lowercase, hyphens, no junk."""
    s = s.lower()
    # Remove common corporate suffixes
    for suffix in ("inc.", "inc", "corp.", "corp", "co., ltd.", "ltd.", "ltd",
                   "co.", "corporation", "electronics", "computer"):
        s = s.replace(suffix, "")
    # Replace non-alphanumeric with hyphens
    s = re.sub(r"[^a-z0-9]+", "-", s)
    # Collapse repeated hyphens and strip leading/trailing
    s = re.sub(r"-+", "-", s).strip("-")
    return s


# Where the PCI devices are (a test points this at a directory of its own).
PCI_DEVICES = hardware.PCI_DEVICES

# PCI vendor IDs for GPU manufacturers.
_GPU_VENDORS = {
    "0x10de": "nvidia",
    "0x8086": "intel",
    "0x1002": "amd",
}

# Human-readable display names for GPU vendors.
_GPU_VENDOR_DISPLAY = {
    "nvidia": "NVIDIA",
    "intel": "Intel",
    "amd": "AMD",
}


def _detect_display_devices() -> list[dict]:
    """Scan PCI sysfs for display-class devices (VGA, 3D, display controllers).

    Returns a list of dicts: {"vendor": "nvidia"|"intel"|"amd", "pci_addr": "0000:01:00.0"}
    Only includes devices with PCI class 0x03xxxx (display subsystem).
    """
    results = []
    seen_vendors = set()
    # The scan itself (class 0x03, the vendor file) is bootc_shared.hardware,
    # which XFCE also uses for the NVIDIA rule.
    for pci_addr, vendor_id in hardware.display_devices(PCI_DEVICES):
        vendor_name = _GPU_VENDORS.get(vendor_id)
        if vendor_name and vendor_name not in seen_vendors:
            seen_vendors.add(vendor_name)
            results.append({"vendor": vendor_name, "pci_addr": pci_addr})
    return results


class Systeminfo:
    """Hardware facts. Disks, TPM, RAM, CPU and UEFI come from
    `fisherman probe --json` (shared/probe/README.md), run once and cached;
    GPU and DMI facts are still read here."""

    _probe = None
    _probe_error = None
    _probed = False
    _nvidia = None
    _gpus = None

    @staticmethod
    def probe(refresh: bool = False):
        """The probe result, or None when it failed (see probe_error).

        Run once; a failure is remembered too, so a missing fisherman is not
        re-run by every page that asks.
        """
        if Systeminfo._probed and not refresh:
            return Systeminfo._probe
        from bootc_installer.utils import fisherman_runner

        try:
            if fisherman_runner.IN_FLATPAK and not os.environ.get(fisherman_probe.FAKE_ENV):
                if not fisherman_runner.stage_on_host():
                    raise fisherman_probe.ProbeError("could not stage fisherman on the host")
            Systeminfo._probe = fisherman_probe.run(fisherman_runner.probe_argv())
            Systeminfo._probe_error = None
        except fisherman_probe.ProbeError as exc:
            logger.error("fisherman probe failed: %s", exc)
            Systeminfo._probe = None
            Systeminfo._probe_error = str(exc)
        Systeminfo._probed = True
        return Systeminfo._probe

    @staticmethod
    def probe_source(args):
        """`fisherman probe --json` scoped to a selected source (#266):
        `args` is bootc_shared.source_check.probe_args(). The result, or
        None when the probe failed. Not cached: a reply belongs to one
        selection. Runs as the desktop user, never through pkexec."""
        from bootc_installer.utils import fisherman_runner

        try:
            if fisherman_runner.IN_FLATPAK and not os.environ.get(fisherman_probe.FAKE_ENV):
                if not fisherman_runner.stage_on_host():
                    raise fisherman_probe.ProbeError("could not stage fisherman on the host")
            return fisherman_probe.run(fisherman_runner.probe_argv() + list(args))
        except fisherman_probe.ProbeError as exc:
            logger.warning("fisherman probe for the selected image failed: %s", exc)
            return None

    @staticmethod
    def probe_error() -> str | None:
        Systeminfo.probe()
        return Systeminfo._probe_error

    @staticmethod
    def unmet_requirements() -> list[str]:
        """fisherman's `system.unmet`; empty when the probe failed, so a
        failed probe never blocks the wizard."""
        result = Systeminfo.probe()
        return fisherman_probe.unmet_requirements(result) if result else []

    @staticmethod
    def is_uefi() -> bool:
        result = Systeminfo.probe()
        return fisherman_probe.is_uefi(result) if result else True

    @staticmethod
    def is_ram_enough() -> bool:
        return "ram" not in Systeminfo.unmet_requirements()

    @staticmethod
    def is_cpu_enough() -> bool:
        return "cpu" not in Systeminfo.unmet_requirements()

    @staticmethod
    def has_nvidia_gpu() -> bool:
        """Detect NVIDIA GPU by checking PCI display-class devices."""
        if Systeminfo._nvidia is not None:
            return Systeminfo._nvidia
        gpus = Systeminfo.detect_gpus()
        Systeminfo._nvidia = any(g["vendor"] == "nvidia" for g in gpus)
        return Systeminfo._nvidia

    @staticmethod
    def detect_gpus() -> list[dict]:
        """Detect all GPU vendors present in the system.

        Returns cached list of {"vendor": "nvidia"|"intel"|"amd", "pci_addr": "..."}.
        Only includes PCI display-class devices (0x03xxxx).
        """
        if Systeminfo._gpus is not None:
            return Systeminfo._gpus
        Systeminfo._gpus = _detect_display_devices()
        return Systeminfo._gpus

    @staticmethod
    def gpu_display_string() -> str:
        """Human-readable GPU summary for UI display.

        Examples: "NVIDIA", "Intel + NVIDIA", "AMD", "Intel"
        """
        gpus = Systeminfo.detect_gpus()
        if not gpus:
            return ""
        # Priority order: nvidia > amd > intel (show discrete first)
        priority = {"nvidia": 0, "amd": 1, "intel": 2}
        vendors = sorted(set(g["vendor"] for g in gpus), key=lambda v: priority.get(v, 99))
        return " + ".join(_GPU_VENDOR_DISPLAY.get(v, v) for v in vendors)

    @staticmethod
    def gpu_icon_name() -> str:
        """Return the appropriate icon name for the primary GPU vendor.

        Uses the highest-priority discrete GPU for the icon.
        Falls back to generic 'video-display-symbolic' if unknown.
        """
        gpus = Systeminfo.detect_gpus()
        if not gpus:
            return "video-display-symbolic"
        priority = {"nvidia": 0, "amd": 1, "intel": 2}
        vendors = sorted(set(g["vendor"] for g in gpus), key=lambda v: priority.get(v, 99))
        primary = vendors[0]
        return f"gpu-{primary}-symbolic"

    @staticmethod
    def is_live() -> bool:
        """Whether the host booted from live media: fisherman's live.is_live.
        Only then may the recipe leave `image` empty. False when the probe
        failed, so an empty image is never sent blind."""
        result = Systeminfo.probe()
        return fisherman_probe.is_live(result) if result else False

    @staticmethod
    def live_image() -> str:
        """The booted image ref on live media (live.live_image); "" otherwise."""
        result = Systeminfo.probe()
        return fisherman_probe.live_image(result) if result else ""

    @staticmethod
    def offline_images() -> list[str]:
        """Image refs in the host's offline stores (offline.images); []
        when the probe failed."""
        result = Systeminfo.probe()
        return fisherman_probe.offline_images(result) if result else []

    @staticmethod
    def has_tpm2() -> bool:
        """Whether a TPM 2.0 is usable, per fisherman's `tpm.usable`.

        fisherman implements shared/tpm/README.md (and honours
        BOOTC_INSTALLER_FAKE_TPM). False when the probe failed: the tpm2-luks
        choices are then hidden rather than offered blind.
        """
        result = Systeminfo.probe()
        return fisherman_probe.tpm_usable(result) if result else False

    @staticmethod
    def secure_boot_off() -> bool:
        """Whether fisherman's probe says Secure Boot is off. A TPM key with
        no PIN then opens the disk for anything started on the computer."""
        result = Systeminfo.probe()
        return fisherman_probe.secure_boot_off(result) if result else False

    @staticmethod
    def generate_hostname(stem: str | None = None) -> str:
        """Propose a hostname like 'marlin-a7c3'.

        Format: {stem}-{4-char hex suffix}, where stem is the branding
        contract's default_hostname (branding.json, else os-release
        DEFAULT_HOSTNAME/ID) unless given. The DMI product name is never used:
        the hostname comes from branding, and a hardware model in it leaks the
        device model on the network. The suffix is a hash of the machine serial
        (random when there is none).
        """
        if stem is None:
            from bootc_shared import branding
            stem = branding.resolve().default_hostname

        # Generate 4-char hex suffix from hardware serial
        serial = (_read_dmi("product_serial")
                  or _read_dmi("board_serial")
                  or os.urandom(4).hex())
        suffix = hashlib.sha256(serial.encode()).hexdigest()[:4]

        hostname = f"{stem}-{suffix}"

        # Final RFC 1123 validation
        if not re.match(r"^[a-z0-9]([a-z0-9-]*[a-z0-9])?$", hostname):
            hostname = f"{_sanitize_hostname_part(stem) or 'localhost'}-{suffix}"

        return hostname
