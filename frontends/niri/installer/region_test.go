package main

// The region of a default click-through (#651): session-get reads the live
// session, ui/recipe.js makes the ConfigureTarget keys of the Session step,
// and configure-target stores them in the mock fishermand. Skips without a
// mock binary, and fails instead when TUNA_REQUIRE_FISHERMAND is set.

import (
	"bytes"
	"encoding/json"
	"os/exec"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
)

// regionJS runs ui/recipe.js (tests/region-target.mjs).
func regionJS(t *testing.T, picks, session map[string]string) (target, recipe map[string]any) {
	t.Helper()
	input, err := json.Marshal(map[string]any{"picks": picks, "session": session})
	if err != nil {
		t.Fatal(err)
	}
	cmd := exec.Command(complianceNode(t), filepath.Join("..", "tests", "region-target.mjs"))
	cmd.Stdin = bytes.NewReader(input)
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("region-target.mjs: %v\n%s", err, out)
	}
	var answer struct{ Target, Recipe map[string]any }
	if err := json.Unmarshal(out, &answer); err != nil {
		t.Fatalf("region-target.mjs printed %q: %v", out, err)
	}
	return answer.Target, answer.Recipe
}

func TestDefaultRegionReachesTheMockDaemon(t *testing.T) {
	if inFlatpak() {
		t.Skip("running inside a Flatpak sandbox")
	}
	for _, c := range []struct {
		name, status, zone string
		picks              map[string]string
		want               map[string]any
	}{
		// The live images: a console keymap and no X11 layout.
		{"untouched", "System Locale: LANG=en_US.UTF-8\n    VC Keymap: us\n   X11 Layout: (unset)", "Europe/Berlin", nil,
			map[string]any{"locale": "en_US.UTF-8", "keymap": "us", "timeZone": "Europe/Berlin"}},
		{"a pick wins", "System Locale: LANG=en_US.UTF-8\n   X11 Layout: us", "UTC", map[string]string{"locale": "de_DE.UTF-8"},
			map[string]any{"locale": "de_DE.UTF-8", "keymap": "us", "timeZone": "UTC"}},
		// One missing value must not cost the others.
		{"no keyboard", "System Locale: LANG=en_US.UTF-8\n    VC Keymap: (unset)\n   X11 Layout: (unset)", "UTC", nil,
			map[string]any{"locale": "en_US.UTF-8", "timeZone": "UTC"}},
		// A layout and a language without Latin letters (#764).
		{"non-Latin picks", "System Locale: LANG=en_US.UTF-8\n   X11 Layout: us", "Europe/Moscow",
			map[string]string{"locale": "ru_RU.UTF-8", "keyboard": "ru"},
			map[string]any{"locale": "ru_RU.UTF-8", "keymap": "ru", "timeZone": "Europe/Moscow"}},
	} {
		t.Run(c.name, func(t *testing.T) {
			dir := t.TempDir()
			writeStub(t, dir, "localectl", "#!/bin/sh\n"+
				"case \"$1\" in\nstatus) cat <<'EOF'\n"+c.status+"\nEOF\n;;\n"+
				"list-locales) echo C.UTF-8; echo en_US.UTF-8; echo de_DE.UTF-8; echo ru_RU.UTF-8 ;;\n"+
				"list-x11-keymap-layouts) echo de; echo ru; echo us ;;\nesac\n")
			writeStub(t, dir, "timedatectl", "#!/bin/sh\n[ \"$1\" = show ] && echo "+c.zone+"\nexit 0\n")
			got := runCLI(t, []string{pathWith(dir), "XDG_RUNTIME_DIR=" + t.TempDir()}, "session-get")
			var state SessionState
			if err := json.Unmarshal([]byte(got.stdout), &state); err != nil {
				t.Fatalf("session-get: %v\n%s%s", err, got.stdout, got.stderr)
			}
			if name := state.Locale.Names["ru_RU.UTF-8"]; name != "Русский (RU)" {
				t.Errorf("ru_RU.UTF-8 is shown as %q", name)
			}
			target, recipe := regionJS(t, c.picks, map[string]string{
				"locale": state.Locale.Current, "keyboard": state.Keyboard.Current, "timezone": state.Timezone.Current})
			if !reflect.DeepEqual(target, c.want) {
				t.Errorf("ConfigureTarget gets %v, want %v", target, c.want)
			}
			// The recipe backend gets the same values.
			if recipe["locale"] != c.want["locale"] || recipe["timezone"] != c.want["timeZone"] {
				t.Errorf("the recipe gets %v", recipe)
			}
			startMockDaemon(t, "happy")
			var out strings.Builder
			if code := daemonConfigureTarget(target, &out); code != 0 {
				t.Errorf("the daemon refused %v: %s", target, out.String())
			}
		})
	}
}

// An empty region value is no choice. The daemon refuses one, and with it
// the language that came along.
func TestDefaultRegionDropsEmptyValues(t *testing.T) {
	startMockDaemon(t, "happy")
	var out strings.Builder
	if code := daemonConfigureTarget(map[string]any{
		"locale": "en_US.UTF-8", "keymap": "", "timeZone": ""}, &out); code != 0 {
		t.Errorf("code %d: %s", code, out.String())
	}
}
