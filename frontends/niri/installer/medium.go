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
		// udev's record needs no privileges to read.
		props := run("udevadm", "info", "--query=property", "--name=/dev/disk/by-uuid/"+uuid)
		for _, prop := range strings.Split(props, "\n") {
			// The filesystems fishermand can copy as a root.
			switch fs, _ := strings.CutPrefix(prop, "ID_FS_TYPE="); fs {
			case "btrfs", "ext4", "xfs":
				return fs
			}
		}
	}
	return ""
}
