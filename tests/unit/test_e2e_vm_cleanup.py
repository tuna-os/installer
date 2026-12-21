"""The owned-resource cleanup of shared/e2e/vm-install.sh on a forced failure (#270).

The real script runs with stub `sudo`, `just` and `losetup` first on PATH, so
no VM, loop device or privilege is involved. Each case checks what was torn
down, what was left alone, and what the receipt says.
"""
import glob
import json
import os
import shutil
import stat
import subprocess
import tempfile
import unittest

REPO = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", ".."))
SCRIPT = os.path.join(REPO, "shared", "e2e", "vm-install.sh")
SENTINEL = "kdeluks2026passphrase"   # the kde driver's test passphrase (test-credentials.json)

STUBS = {
    "sudo": '#!/bin/bash\nexec "$@"\n',
    "losetup": "#!/bin/bash\nexit 1\n",   # `losetup <dev>`: not attached, so never owned
    "just": """#!/bin/bash
echo "$*" >> "$STUB_LOG"
case "$1" in
  build) [ "$STUB_FAIL" = build ] && exit 1 ;;
  setup-loop) echo /dev/loop99 > "$E2E_VM_LOOPDEV"; touch "$2" ;;
  cleanup-loop) [ "$STUB_FAIL" = cleanup ] && exit 1 ;;
esac
exit 0
""",
    "fisherman": '#!/bin/bash\necho "installing with passphrase ' + SENTINEL + '"\nexit 1\n',
}
RECIPE = {
    "disk": "/dev/loop-none", "image": "ghcr.io/example/canary:latest", "bootloader": "grub",
    "encryption": {"type": "luks-passphrase", "passphrase": "<redacted:encryption.passphrase>"},
    "user": {"name": "u", "password": "<redacted:user.password>"},
}


@unittest.skipUnless(shutil.which("bash") and shutil.which("python3"), "needs bash and python3")
class VmCleanup(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="vm-cleanup-test.")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.bin = os.path.join(self.tmp, "bin")
        os.mkdir(self.bin)
        for name, body in STUBS.items():
            path = os.path.join(self.bin, name)
            with open(path, "w") as fh:
                fh.write(body)
            os.chmod(path, os.stat(path).st_mode | stat.S_IXUSR)
        self.fish = os.path.join(self.tmp, "fisherman")
        os.mkdir(self.fish)
        self.out = os.path.join(self.tmp, "out")
        self.disk = os.path.join(self.tmp, "disk.img")
        self.log = os.path.join(self.tmp, "just.log")
        self.unrelated = os.path.join(self.tmp, "disk.img.other")   # next to the disk file
        with open(self.unrelated, "w") as fh:
            fh.write("not ours")
        self.recipe = os.path.join(self.tmp, "recipe.redacted.json")
        with open(self.recipe, "w") as fh:
            json.dump(RECIPE, fh)

    def run_script(self, fail):
        env = dict(os.environ, PATH=self.bin + os.pathsep + os.environ["PATH"],
                   E2E_VM_OUT=self.out, E2E_VM_DISK=self.disk, E2E_VM_FISH=self.fish,
                   E2E_VM_LOOPDEV=os.path.join(self.tmp, "loopdev.txt"),
                   E2E_VM_FISHERMAN=os.path.join(self.bin, "fisherman"),
                   STUB_LOG=self.log, STUB_FAIL=fail)
        env.pop("GITHUB_ACTIONS", None)
        proc = subprocess.run(["bash", SCRIPT, self.recipe, "kde"], env=env, timeout=60,
                              capture_output=True, text=True)
        with open(os.path.join(self.out, "receipt-kde.json")) as fh:
            rec = json.load(fh)
        calls = open(self.log).read().splitlines() if os.path.exists(self.log) else []
        self.assertTrue(os.path.exists(self.unrelated), "an unrelated file was removed")
        self.assertNotIn(SENTINEL, proc.stdout + proc.stderr)
        for path in glob.glob(os.path.join(self.out, "**"), recursive=True):
            if os.path.isfile(path):
                with open(path, errors="replace") as fh:
                    self.assertNotIn(SENTINEL, fh.read(), path)
        return proc, rec, calls

    def outcomes(self, rec):
        return {a["id"]: a["outcome"] for a in rec["assertions"]}

    def private_dir(self, rec):
        return os.path.join("/tmp", rec["identity"]["session"])

    def test_failure_before_the_loop_is_attached(self):
        proc, rec, calls = self.run_script("build")
        self.assertNotEqual(0, proc.returncode)
        self.assertNotIn("cleanup-loop", " ".join(calls))
        self.assertEqual("ok", rec["cleanup"]["outcome"])
        self.assertEqual({"install": "failed", "boot": "not-run"}, self.outcomes(rec))
        self.assertFalse(os.path.exists(self.private_dir(rec)))
        self.assertFalse(os.path.exists(self.disk))

    def test_failure_after_the_loop_is_attached(self):
        proc, rec, calls = self.run_script("install")
        self.assertNotEqual(0, proc.returncode)
        self.assertIn("cleanup-loop", calls)
        self.assertFalse(os.path.exists(self.disk))
        self.assertEqual("ok", rec["cleanup"]["outcome"])
        self.assertEqual("failed", self.outcomes(rec)["install"])
        self.assertFalse(os.path.exists(self.private_dir(rec)))

    def test_cleanup_failure_is_recorded_beside_the_original_failure(self):
        proc, rec, calls = self.run_script("cleanup")
        self.assertNotEqual(0, proc.returncode)
        self.assertIn("cleanup-loop", calls)
        self.assertEqual("failed", rec["cleanup"]["outcome"])
        self.assertIn("loop device", rec["cleanup"]["detail"])
        self.assertEqual("failed", self.outcomes(rec)["install"])   # the original failure stays
        self.assertNotEqual("passed", rec["outcome"])
        self.assertFalse(os.path.exists(self.disk))


if __name__ == "__main__":
    unittest.main()
