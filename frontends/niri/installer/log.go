// Persistent install log.
//
// installProc's stdout/stderr in the QML frontend only ever fill an
// in-memory `installLog` property, shown on the Done page, and gone when the
// window closes. Both install paths, the recipe (runInstall) and fishermand
// (daemonInstall), also write what they show to this file, each line as it
// arrives and without the recovery key (redact.go). A log that cannot be
// opened or written does not stop the install.
//
// The rule for all frontends is "Install log" in
// ../../../shared/progress/README.md.

package main

import (
	"fmt"
	"io"
	"os"
	"path/filepath"
)

// installLogDir returns $XDG_STATE_HOME/tuna-installer, defaulting to
// ~/.local/state/tuna-installer per the XDG Base Directory spec — state that
// should survive the session, unlike $XDG_RUNTIME_DIR (tmpfs, used elsewhere
// in this package for the passphrase-bearing recipe, which must NOT survive).
func installLogDir() string {
	if base := os.Getenv("XDG_STATE_HOME"); base != "" {
		return filepath.Join(base, "tuna-installer")
	}
	home, err := os.UserHomeDir()
	if err != nil {
		return ""
	}
	return filepath.Join(home, ".local", "state", "tuna-installer")
}

// installLogDisplayPath is the file openInstallLog appends to, for `detect`
// ("logPath") and `log-path`: the QML names it next to its Copy button, the
// way dialog_output.py shows the same file. "" when no home is known — a
// log path the UI cannot name is a missing affordance, not a failure.
func installLogDisplayPath() string {
	dir := installLogDir()
	if dir == "" {
		return ""
	}
	return filepath.Join(dir, "install.log")
}

// openInstallLog opens the persistent install log for appending, creating
// its directory if needed. Appending (not truncating) keeps an earlier
// failed attempt's output on disk instead of overwriting it when the user
// retries.
func openInstallLog() (*os.File, error) {
	dir := installLogDir()
	if dir == "" {
		return nil, fmt.Errorf("could not determine install log directory: no home")
	}
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return nil, err
	}
	// 0600: the log records a privileged install. Both install paths write
	// it through redactedLog, so the LUKS recovery key is not in it (#337).
	return os.OpenFile(filepath.Join(dir, "install.log"), os.O_WRONLY|os.O_CREATE|os.O_APPEND, 0o600)
}

// bestEffortWriter is the log side of an install. The log is a copy of what
// the user sees, so its errors go no further: the first one is a warning, and
// after it nothing more is written. An error returned from here would reach
// io.MultiWriter, and exec.Cmd.Wait would then report a failed install.
// One goroutine at a time: redactedLog holds its lock for each write.
type bestEffortWriter struct {
	out    io.Writer
	warn   io.Writer
	failed bool
}

func (w *bestEffortWriter) Write(p []byte) (int, error) {
	if !w.failed {
		if _, err := w.out.Write(p); err != nil {
			w.failed = true
			fmt.Fprintf(w.warn, "install log: %v\n", err)
		}
	}
	return len(p), nil
}

// startInstallLog opens the log and writes the header line of this run. The
// caller writes through the returned writer and calls closeLog at the end. When
// the log does not open, the writer drops everything.
func startInstallLog(warn io.Writer, header string) (log io.Writer, closeLog func()) {
	file, err := openInstallLog()
	if err != nil {
		fmt.Fprintf(warn, "install log: %v\n", err)
		return io.Discard, func() {}
	}
	log = &bestEffortWriter{out: file, warn: warn}
	fmt.Fprintln(log, header)
	return log, func() { _ = file.Close() }
}
