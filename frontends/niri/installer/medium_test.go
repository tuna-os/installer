package main

import (
	"encoding/json"
	"testing"
)

// #747: the daemon copies the medium's root partition, the one root=UUID= on
// the kernel command line names, so `detect` reports that partition's
// filesystem for Confirm, and "" when it cannot be read.
func TestDetectReportsTheMediumFilesystemOnTheDaemonPath(t *testing.T) {
	if inFlatpak() {
		t.Skip("running inside a Flatpak sandbox")
	}
	const cmdline = "BOOT_IMAGE=vmlinuz root=UUID=9f3a-01 ro quiet"
	cases := []struct{ name, backend, cmdline, fstype, want string }{
		{"btrfs", "daemon", cmdline, "btrfs", "btrfs"},
		{"xfs", "daemon", cmdline, "xfs", "xfs"},
		{"no root UUID", "daemon", "root=live:CDLABEL=x", "btrfs", ""},
		{"no answer", "daemon", cmdline, "", ""},
		{"not a root filesystem", "daemon", cmdline, "squashfs", ""},
		{"recipe path", "legacy", cmdline, "btrfs", ""},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			dir := t.TempDir()
			writeStub(t, dir, "cat", "#!/bin/sh\necho '"+tc.cmdline+"'\n")
			writeStub(t, dir, "udevadm", "#!/bin/sh\n"+
				"for last; do :; done\n"+
				"[ \"$last\" = --name=/dev/disk/by-uuid/9f3a-01 ] && "+
				"printf 'DEVTYPE=partition\\nID_FS_TYPE=%s\\n' '"+tc.fstype+"'\n")
			got := runCLI(t, []string{pathWith(dir), "XDG_RUNTIME_DIR=" + t.TempDir(),
				"TUNA_INSTALLER_BACKEND=" + tc.backend,
				"TUNA_FISHERMAN_SOCKET=" + dir + "/none"}, "detect")
			var facts struct {
				MediumFilesystem string `json:"mediumFilesystem"`
			}
			if err := json.Unmarshal([]byte(got.stdout), &facts); err != nil {
				t.Fatalf("stdout is not JSON: %v\n%s", err, got.stdout)
			}
			if facts.MediumFilesystem != tc.want {
				t.Errorf("mediumFilesystem = %q, want %q", facts.MediumFilesystem, tc.want)
			}
		})
	}
}
