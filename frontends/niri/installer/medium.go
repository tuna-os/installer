package main

import "strings"

// mediumFilesystem is the filesystem of the live medium's root on the daemon
// path, "" on the recipe path or when it cannot be read. fishermand copies
// that partition, so this, and no recipe key, is what gets installed (#747).
// It finds the partition as fishermand does: root=UUID= on the kernel command
// line (`/` itself may be an overlay).
func mediumFilesystem() string {
	if !useDaemon() {
		return ""
	}
	run := func(argv ...string) string {
		return strings.TrimSpace(runHostQuery(sessionTimeout, hostCommand(argv...)...))
	}
	for _, arg := range strings.Fields(run("cat", "/proc/cmdline")) {
		uuid, ok := strings.CutPrefix(arg, "root=UUID=")
		if !ok || strings.Contains(uuid, "/") {
			continue
		}
		// The filesystems fishermand can copy as a root.
		switch fs := run("lsblk", "-ndo", "FSTYPE", "/dev/disk/by-uuid/"+uuid); fs {
		case "btrfs", "ext4", "xfs":
			return fs
		}
	}
	return ""
}
