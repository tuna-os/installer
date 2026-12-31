#!/usr/bin/env python3
"""End to end: one of the installers on Rune (<name>-rune/), from Welcome to
Done, through the real backend launch path. The frontends share the wizard,
so this one driver serves all of them.

The app runs as a person starts it. A build with the cargo feature `e2e`
fills in the pages by itself when BOOTC_TEST is set
(shared/wizard/src/drive.rs); everything after a press is the installer's own
code. It has the deprecated backend, the `fisherman` command: a runner has no
daemon, and shared/wizard walks against the one of fishermand itself. The only substitutions are the ones shared/e2e/setup.sh makes on the
host, as for tests/e2e/run_gnome.py.

    xvfb-run -a python3 tests/e2e/run_rune.py gnome-rune path/to/bootc-installer-gnome

A frontend with a passphrase in shared/e2e/test-credentials.json also encrypts
the disk with it, so the VM test unlocks and checks a LUKS root (#325).

Exit 0 only when the last page reported success and the shim recorded the
recipe; shared/e2e/check-recipe.py judges the recipe afterwards.
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
E2E_DIR = Path(os.environ.get("TUNA_E2E_DIR", "/tmp/tuna-e2e"))
TIMEOUT = float(os.environ.get("TUNA_E2E_TIMEOUT", "120"))
# What shared/wizard/src/drive.rs types.
ACCOUNT = {"username": "e2euser", "password": "e2e-password"}
REGION = {"locale": "de_DE.UTF-8", "keyboard": {"layout": "de"}, "timezone": "Europe/Berlin"}


def fail(why):
    print(f"FAIL: {why}", file=sys.stderr)
    return 1


def main():
    frontend = sys.argv[1]
    binary = Path(sys.argv[2]).resolve()
    catalog = json.loads((REPO / "shared/e2e/catalog.json").read_text(encoding="utf-8"))
    image = catalog["default_image"]
    # The shipped recipe with the shared catalog, as tests/e2e/run_gnome.py
    # has it: `imgref` names the image, so there is no page to pick it on.
    recipe = json.loads((REPO / "recipe.json").read_text(encoding="utf-8"))
    recipe["images"] = catalog["images"]
    recipe["imgref"] = image
    recipe["steps"].pop("image", None)
    E2E_DIR.mkdir(parents=True, exist_ok=True)
    (E2E_DIR / "catalog.json").write_text(json.dumps(catalog, indent=2))
    system = E2E_DIR / f"{frontend}-sys-recipe.json"
    system.write_text(json.dumps(recipe, indent=2))
    received = E2E_DIR / "recipe.json"
    received.unlink(missing_ok=True)
    credentials = json.loads((REPO / "shared/e2e/test-credentials.json").read_text(encoding="utf-8"))
    passphrase = credentials["frontends"][frontend].get("encryption.passphrase")

    with tempfile.TemporaryDirectory() as state:
        env = {k: v for k, v in os.environ.items() if k not in ("BOOTC_DEMO", "WAYLAND_DISPLAY")}
        env.update(BOOTC_CUSTOM_RECIPE=str(system), BOOTC_TEST="1", TUNA_INSTALLER_BACKEND="legacy", XDG_STATE_HOME=state,
                   BOOTC_APP_ID="org.bootcinstaller.InstallerE2E")
        env.pop("BOOTC_TEST_ENCRYPT", None)
        if passphrase:
            env["BOOTC_TEST_ENCRYPT"] = "1"
        try:
            run = subprocess.run([binary], env=env, timeout=TIMEOUT, text=True,
                                 stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        except subprocess.TimeoutExpired as expired:
            output = expired.stdout or b""
            print(output.decode(errors="replace") if isinstance(output, bytes) else output)
            return fail(f"the installer was not done after {TIMEOUT:.0f}s")
        print(run.stdout)
        if run.returncode != 0:
            return fail(f"the installer ended with {run.returncode}")
        if "[e2e] succeeded: true" not in run.stdout:
            return fail("the last page did not report success")
        log = Path(state, "tuna-installer", "install.log")
        if not log.exists() or '"type":"complete"' not in log.read_text(encoding="utf-8"):
            return fail(f"no completion event in {log}")
        said = run.stdout + log.read_text(encoding="utf-8")
        if ACCOUNT["password"] in said:
            return fail("the password is in the output or the log")
        if passphrase and passphrase in said:
            return fail("the passphrase is in the output or the log")

    if not received.exists():
        return fail("the shim recorded no recipe")
    recipe = json.loads(received.read_text(encoding="utf-8"))
    user = recipe.get("user") or {}
    if user.get("username") != ACCOUNT["username"] or user.get("password") != ACCOUNT["password"]:
        return fail("fisherman did not receive the account that was typed")
    encryption = recipe.get("encryption") or {}
    wanted = ({"type": "luks-passphrase", "passphrase": passphrase} if passphrase
              else {"type": "none"})
    if encryption.get("type") != wanted["type"] or encryption.get("passphrase", "") != wanted.get("passphrase", ""):
        return fail(f"fisherman did not receive the {wanted['type']!r} encryption that was picked")
    region = {key: recipe.get(key) for key in REGION}
    if region != REGION:
        return fail(f"fisherman received {region}, not {REGION}")
    if recipe.get("targetImgref") != image:
        return fail(f"fisherman received targetImgref {recipe.get('targetImgref')!r}, not {image!r}")
    print(f"OK: {frontend} reached Done through the real backend launch path")
    return 0


if __name__ == "__main__":
    sys.exit(main())
