package main

// handoff: after the install and the recovery key, the daemon hands the new
// system over. The call runs once on entry with no mode; Continue quits
// into a kept session, Restart boots the new system. Read as text.

import (
	"bytes"
	"encoding/json"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

func TestHandoffPage(t *testing.T) {
	qml := readQML(t)
	for _, want := range []string{
		`objectName: "handoffTitle"`,
		`objectName: "handoffBody"`,
		`objectName: "handoffContinueButton"`,
		`objectName: "handoffNotNowButton"`,
		`objectName: "handoffRebootButton"`,
		`objectName: "handoffRetryButton"`,
		// The call runs once on entry with no mode: the daemon decides.
		`if (root.currentPage === 14) root.startHandoff()`,
		`command: [root.backendBin, "handoff"]`,
		`answer.sessionKeepsRunning === true`,
		// The page matches Probe's handoff hint: migrate, soft_reboot,
		// or reboot when the hint is missing.
		`root.handoffMode = facts.handoffMode || "reboot"`,
		`HandoffJs.handoffBody(root.handoffMode, root.handoffStarted, root.handoffError, qsTr)`,
		`if (root.showHandoffScreen) pages.push(14)`,
		`case 14: if (root.handoffKeepsRunning && root.handoffError === "") Qt.quit(); break`,
	} {
		if !strings.Contains(qml, want) {
			t.Errorf("installer.qml has no %q", want)
		}
	}
}

// handoffBodyJS runs ui/handoff.js (tests/handoff-copy.mjs).
func handoffBodyJS(t *testing.T, in map[string]any) string {
	t.Helper()
	node := complianceNode(t)
	input, _ := json.Marshal(in)
	cmd := exec.Command(node, filepath.Join("..", "tests", "handoff-copy.mjs"))
	cmd.Stdin = bytes.NewReader(input)
	out, err := cmd.Output()
	if err != nil {
		t.Fatalf("handoff-copy.mjs: %v", err)
	}
	var got string
	if err := json.Unmarshal(out, &got); err != nil {
		t.Fatalf("handoff-copy.mjs printed %q: %v", out, err)
	}
	return got
}

// The rendered body for each wire mode, from the model. An unknown, missing
// or prose-spelled mode reads as the reboot copy.
func TestHandoffBodyCopy(t *testing.T) {
	const (
		migrate    = "The live session has become the installed system. Data from this session carries over."
		softReboot = "Restart now to boot into the installed copy. Data from this session does not carry over."
		reboot     = "Restart now to boot into the installed system."
	)
	for _, c := range []struct{ mode, want string }{
		{"migrate", migrate},
		{"soft_reboot", softReboot},
		{"reboot", reboot},
		{"soft-reboot", reboot},
		{"", reboot},
		{"nonsense", reboot},
	} {
		got := handoffBodyJS(t, map[string]any{"mode": c.mode, "started": true, "error": ""})
		if got != c.want {
			t.Errorf("mode %q: body %q, want %q", c.mode, got, c.want)
		}
	}
	// A missing mode (null) is the reboot copy too.
	if got := handoffBodyJS(t, map[string]any{"mode": nil, "started": true}); got != reboot {
		t.Errorf("missing mode: body %q", got)
	}
	if got := handoffBodyJS(t, map[string]any{"mode": "migrate", "started": false}); got != "Handing the installed system over…" {
		t.Errorf("before the call: body %q", got)
	}
	if got := handoffBodyJS(t, map[string]any{"mode": "migrate", "started": true, "error": "boom"}); got != "boom" {
		t.Errorf("error: body %q", got)
	}
}
