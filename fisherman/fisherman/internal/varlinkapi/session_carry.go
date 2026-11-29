package varlinkapi

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
)

// liveUser is the account the live session runs as.
const liveUser = "liveuser"

// carrySession gives the new account the desktop session the live system
// runs. GDM picks the session of a user from
// /var/lib/AccountsService/users/<user> (Session=, XSession=); the medium
// writes that record for liveuser only. For the account the installer
// creates, GDM found none and started GNOME Shell on a Brussels (xfwl4)
// image: upstream GDM does not honour DefaultSession= of custom.conf (tunaOS
// run 46211400923, brussels:xfce).
//
// Nothing carried, nothing written: no record for liveuser, or one without a
// Session=, leaves the target alone, as does a deployment whose var is not an
// ostree stateroot's. The record is root-owned, mode 0600.
func (r Real) carrySession(d, user string) error {
	host := r.Root
	if host == "" {
		host = "/"
	}
	b, err := os.ReadFile(filepath.Join(host, "var/lib/AccountsService/users", liveUser))
	if err != nil {
		return nil
	}
	session, xsession := "", ""
	for _, l := range strings.Split(string(b), "\n") {
		if v, ok := strings.CutPrefix(strings.TrimSpace(l), "Session="); ok {
			session = v
		}
		if v, ok := strings.CutPrefix(strings.TrimSpace(l), "XSession="); ok {
			xsession = v
		}
	}
	if session == "" && xsession == "" {
		return nil
	}
	if session == "" {
		session = xsession
	}
	if xsession == "" {
		xsession = session
	}
	if strings.ContainsAny(session+xsession+user, "\n\r/") {
		return fmt.Errorf("refusing to carry the session %q", session)
	}
	// <stateroot>/deploy/<checksum>.<n> is a deployment, <stateroot>/var its /var.
	stateroot := filepath.Dir(filepath.Dir(d))
	if filepath.Base(filepath.Dir(d)) != "deploy" {
		return nil
	}
	dir := filepath.Join(stateroot, "var/lib/AccountsService/users")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return err
	}
	rec := fmt.Sprintf("[User]\nSession=%s\nXSession=%s\nSystemAccount=false\n", session, xsession)
	path := filepath.Join(dir, user)
	if err := os.WriteFile(path, []byte(rec), 0o600); err != nil {
		return err
	}
	return os.Chmod(path, 0o600)
}
