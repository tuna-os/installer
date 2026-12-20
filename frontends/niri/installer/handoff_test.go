package main

// handoff: after the install and the recovery key, the daemon hands the new
// system over. The call runs once on entry with no mode; Continue quits
// into a kept session, Restart boots the new system. Read as text.

import (
	"bytes"
	"encoding/json"
	"os"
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
		`HandoffJs.handoffKey(root.handoffMode, root.handoffStarted, root.handoffError)`,
		`qsTr("Handing the installed system over…")`,
		`qsTr("The live session has become the installed system. Data from this session carries over.")`,
		`qsTr("Restart now to boot into the installed copy. Data from this session does not carry over.")`,
		`qsTr("Restart now to boot into the installed system.")`,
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

// The body key for each wire mode, from the model. An unknown, missing or
// prose-spelled mode reads as the reboot copy.
func TestHandoffBodyKey(t *testing.T) {
	for _, c := range []struct{ mode, want string }{
		{"migrate", "migrate"},
		{"soft_reboot", "soft_reboot"},
		{"reboot", "reboot"},
		{"soft-reboot", "reboot"},
		{"", "reboot"},
		{"nonsense", "reboot"},
	} {
		got := handoffBodyJS(t, map[string]any{"mode": c.mode, "started": true, "error": ""})
		if got != c.want {
			t.Errorf("mode %q: key %q, want %q", c.mode, got, c.want)
		}
	}
	if got := handoffBodyJS(t, map[string]any{"mode": nil, "started": true}); got != "reboot" {
		t.Errorf("missing mode: key %q", got)
	}
	if got := handoffBodyJS(t, map[string]any{"mode": "migrate", "started": false}); got != "pending" {
		t.Errorf("before the call: key %q", got)
	}
	if got := handoffBodyJS(t, map[string]any{"mode": "migrate", "started": true, "error": "boom"}); got != "error" {
		t.Errorf("error: key %q", got)
	}
}

// handoff.js holds no user-facing text: the strings stay qsTr literals in
// installer.qml, where lupdate extracts them.
func TestHandoffJSHasNoText(t *testing.T) {
	data, err := os.ReadFile(filepath.Join("..", "ui", "handoff.js"))
	if err != nil {
		t.Fatal(err)
	}
	src := string(data)
	if lits := bareLiterals(src); len(lits) != 0 {
		t.Errorf("handoff.js has prose literals: %q", lits)
	}
	if strings.Contains(src, "tr(") {
		t.Error("handoff.js calls tr(")
	}
}
