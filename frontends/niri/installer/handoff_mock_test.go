package main

// The handoff mode the frontend reads from the mock fishermand, for each
// scenario that names one. A mode the parser does not know must not pass for
// the right one: soft_reboot read as reboot fails here. Skips when there is
// no mock binary (FISHERMAND_BIN, or fishermand on PATH), and fails instead
// when TUNA_REQUIRE_FISHERMAND is set.

import (
	"os"
	"os/exec"
	"path/filepath"
	"testing"
	"time"
)

func mockFishermandBinary() string {
	if p := os.Getenv("FISHERMAND_BIN"); p != "" {
		return p
	}
	if p, err := exec.LookPath("fishermand"); err == nil {
		return p
	}
	return ""
}

// startMockDaemon runs the mock fishermand for one scenario and points the
// frontend at it for the life of the test.
func startMockDaemon(t *testing.T, scenario string) {
	t.Helper()
	bin := mockFishermandBinary()
	if bin == "" {
		if os.Getenv("TUNA_REQUIRE_FISHERMAND") != "" {
			t.Fatal("TUNA_REQUIRE_FISHERMAND is set and there is no mock fishermand")
		}
		t.Skip("no mock fishermand: set FISHERMAND_BIN (go build ./cmd/fishermand in fisherman)")
	}
	dir := t.TempDir()
	cmd := exec.Command(bin, "--mock", "--scenario", scenario,
		"--socket-dir", dir, "--step-delay", "2ms")
	if err := cmd.Start(); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		_ = cmd.Process.Kill()
		_ = cmd.Wait()
	})
	sock := filepath.Join(dir, "io.tunaos.Fisherman")
	deadline := time.Now().Add(5 * time.Second)
	for {
		if _, err := os.Stat(sock); err == nil {
			break
		}
		if time.Now().After(deadline) {
			t.Fatal("the mock daemon did not open its socket")
		}
		time.Sleep(25 * time.Millisecond)
	}
	t.Setenv(daemonEnvSocket, sock)
	t.Setenv(daemonEnvBackend, "daemon")
}

func TestHandoffModesFromMockScenarios(t *testing.T) {
	for _, c := range []struct{ scenario, mode string }{
		{"happy", "reboot"},
		{"handoff-migrate", "migrate"},
		{"handoff-soft-reboot", "soft_reboot"},
	} {
		t.Run(c.scenario, func(t *testing.T) {
			startMockDaemon(t, c.scenario)
			facts, err := daemonProbeFacts()
			if err != nil {
				t.Fatal(err)
			}
			if facts.HandoffMode != c.mode {
				t.Errorf("scenario %s: handoff mode %q, want %q", c.scenario, facts.HandoffMode, c.mode)
			}
		})
	}
}
