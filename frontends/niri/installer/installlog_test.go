// The "Install log" section of ../../../shared/progress/README.md, on both
// install paths: the fishermand path writes the log too, and a log that
// cannot be opened or written does not stop the install (#457).

package main

import (
	"bytes"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const daemonLogHeader = "=== install started: fishermand Install ===\n"

// installPeer is a fishermand that answers Install with events.
func installPeer(t *testing.T, events ...string) {
	t.Helper()
	replies := make([]string, len(events))
	for i, event := range events {
		replies[i] = reply(event, i < len(events)-1)
	}
	withDaemonSocket(t, scriptedPeer(t, map[string][]string{
		"io.tunaos.Fisherman.Install": replies,
	}))
}

const (
	stepEvent      = `{"event":"step_started","stepId":"partition","stepIndex":1,"totalSteps":10,"overallPct":4}`
	completeEvent  = `{"event":"complete","overallPct":100}`
	cancelledEvent = `{"event":"cancelled"}`
	failedEvent    = `{"event":"failed","message":"no space left"}`
)

func readInstallLog(t *testing.T) string {
	t.Helper()
	data, err := os.ReadFile(installLogDisplayPath())
	if err != nil {
		t.Fatal(err)
	}
	return string(data)
}

func TestDaemonInstallWritesTheLogAndAppends(t *testing.T) {
	t.Setenv("XDG_STATE_HOME", t.TempDir())
	installPeer(t, stepEvent, completeEvent)
	want := ""
	for run := 1; run <= 2; run++ {
		var stdout, stderr bytes.Buffer
		if code := daemonInstall(installRecipe, &stdout, &stderr); code != 0 {
			t.Fatalf("run %d: exit %d: %s", run, code, stderr.String())
		}
		if n := strings.Count(stdout.String(), "\n"); n != 2 {
			t.Fatalf("run %d: %d lines on stdout, want 2:\n%s", run, n, stdout.String())
		}
		want += daemonLogHeader + stdout.String() + "=== fishermand install: complete ===\n"
		if got := readInstallLog(t); got != want {
			t.Fatalf("run %d: install.log:\n%s\nwant:\n%s", run, got, want)
		}
	}
}

func TestDaemonInstallExitCodeAndEndLine(t *testing.T) {
	for _, c := range []struct {
		name, event, end string
		code             int
	}{
		{"cancelled", cancelledEvent, "cancelled", 130},
		{"failed", failedEvent, "failed", 1},
		{"bad event", `{"event":7}`, "failed", 1},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Setenv("XDG_STATE_HOME", t.TempDir())
			installPeer(t, stepEvent, c.event)
			var stdout, stderr bytes.Buffer
			if code := daemonInstall(installRecipe, &stdout, &stderr); code != c.code {
				t.Errorf("exit %d, want %d: %s", code, c.code, stderr.String())
			}
			// What the user saw, on either stream, is in the log.
			want := daemonLogHeader + stdout.String() + stderr.String() +
				"=== fishermand install: " + c.end + " ===\n"
			if got := readInstallLog(t); got != want {
				t.Errorf("install.log:\n%s\nwant:\n%s", got, want)
			}
		})
	}
}

func TestDaemonInstallLogsAnUnreachableDaemonAndACallError(t *testing.T) {
	for _, c := range []struct {
		name, sock, want string
	}{
		{"dial", filepath.Join(t.TempDir(), "nobody"), "fishermand: "},
		{"call", scriptedPeer(t, map[string][]string{"io.tunaos.Fisherman.Install": {
			`{"error":"io.tunaos.Fisherman.InvalidConfig","parameters":{}}`}}),
			"fishermand Install: io.tunaos.Fisherman.InvalidConfig\n"},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Setenv("XDG_STATE_HOME", t.TempDir())
			t.Setenv(daemonEnvSocket, c.sock)
			var stdout, stderr bytes.Buffer
			if code := daemonInstall(installRecipe, &stdout, &stderr); code != 1 {
				t.Errorf("exit %d, want 1", code)
			}
			if !strings.HasPrefix(stderr.String(), c.want) {
				t.Errorf("stderr = %q, want %q", stderr.String(), c.want)
			}
			want := daemonLogHeader + stderr.String() + "=== fishermand install: failed ===\n"
			if got := readInstallLog(t); got != want {
				t.Errorf("install.log:\n%s\nwant:\n%s", got, want)
			}
		})
	}
}

// The recipe holds the passphrase: no part of it goes to the log.
func TestDaemonInstallKeepsTheRecipeOutOfTheLog(t *testing.T) {
	t.Setenv("XDG_STATE_HOME", t.TempDir())
	installPeer(t, completeEvent)
	secret := "correct-horse-battery-staple-9"
	recipe := `{"disk":"/dev/vda","filesystem":"xfs","image":"example.com/os:1","hostname":"h",` +
		`"encryption":{"type":"luks-passphrase","passphrase":"` + secret + `"}}`
	var stdout, stderr bytes.Buffer
	if code := daemonInstall(recipe, &stdout, &stderr); code != 0 {
		t.Fatalf("exit %d: %s", code, stderr.String())
	}
	if got := readInstallLog(t); strings.Contains(got, secret) || strings.Contains(got, "/dev/vda") {
		t.Errorf("the recipe is in install.log:\n%s", got)
	}
}

// brokenLogs are the two ways a log fails: it does not open, and each write
// to it fails. No chmod: CI can run as root.
var brokenLogs = []struct {
	name  string
	setup func(t *testing.T, stateHome string)
}{
	{"cannot be opened", func(t *testing.T, stateHome string) {
		if err := os.WriteFile(filepath.Join(stateHome, "tuna-installer"), nil, 0o600); err != nil {
			t.Fatal(err)
		}
	}},
	{"cannot be written", func(t *testing.T, stateHome string) {
		if _, err := os.Stat("/dev/full"); err != nil {
			t.Skip("no /dev/full")
		}
		dir := filepath.Join(stateHome, "tuna-installer")
		if err := os.Mkdir(dir, 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.Symlink("/dev/full", filepath.Join(dir, "install.log")); err != nil {
			t.Fatal(err)
		}
	}},
}

func TestDaemonInstallGoesOnWithABrokenLog(t *testing.T) {
	for _, broken := range brokenLogs {
		t.Run(broken.name, func(t *testing.T) {
			state := t.TempDir()
			t.Setenv("XDG_STATE_HOME", state)
			broken.setup(t, state)
			installPeer(t, stepEvent, completeEvent)
			var stdout, stderr bytes.Buffer
			if code := daemonInstall(installRecipe, &stdout, &stderr); code != 0 {
				t.Errorf("exit %d, want 0", code)
			}
			if n := strings.Count(stdout.String(), "\n"); n != 2 {
				t.Errorf("%d lines on stdout, want 2:\n%s", n, stdout.String())
			}
			if n := strings.Count(stderr.String(), "install log: "); n != 1 {
				t.Errorf("%d warnings on stderr, want 1:\n%s", n, stderr.String())
			}
		})
	}
}

func TestRecipeInstallGoesOnWithABrokenLog(t *testing.T) {
	for _, broken := range brokenLogs {
		t.Run(broken.name, func(t *testing.T) {
			state := t.TempDir()
			broken.setup(t, state)
			_, stdin, code, out := runInstallWithStubState(t, state, "pkexec", false, 0, installRecipe)
			if code != 0 {
				t.Errorf("exit %d, want 0:\n%s", code, out)
			}
			if stdin == "" {
				t.Error("fisherman did not get the recipe")
			}
			if !strings.Contains(out, stubOutput) {
				t.Errorf("fisherman's line is not in the output:\n%s", out)
			}
			if n := strings.Count(out, "install log: "); n != 1 {
				t.Errorf("%d warnings, want 1:\n%s", n, out)
			}
		})
	}
}

type failingWriter struct{ calls int }

func (w *failingWriter) Write([]byte) (int, error) {
	w.calls++
	return 0, errors.New("disk full")
}

func TestBestEffortWriterReportsNoErrorAndWarnsOnce(t *testing.T) {
	broken, warnings := &failingWriter{}, &bytes.Buffer{}
	w := &bestEffortWriter{out: broken, warn: warnings}
	for i := 0; i < 3; i++ {
		if n, err := w.Write([]byte("line\n")); n != 5 || err != nil {
			t.Errorf("Write() = %d, %v, want 5, nil", n, err)
		}
	}
	if broken.calls != 1 {
		t.Errorf("%d writes to the broken log, want 1", broken.calls)
	}
	if got, want := warnings.String(), "install log: disk full\n"; got != want {
		t.Errorf("warnings = %q, want %q", got, want)
	}
}
