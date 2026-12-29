package main

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const guardCatalog = `{"images": [{"name": "OS", "imgref": "registry.example/os:stable",
	"nvidia_imgref": "registry.example/os-nvidia:stable"}]}`

// "Install this system" (an empty image) on live media whose image the
// ISO's or the operator's catalog does not have is refused before fisherman
// is started (#733).
func TestInstallRefusesALiveImageTheCatalogDoesNotHave(t *testing.T) {
	if inFlatpak() {
		t.Skip("running inside a Flatpak sandbox")
	}
	chosen := strings.Replace(installRecipe, `{`, `{"image":"registry.example/os:stable",`, 1)
	cases := []struct {
		name, live, catalog, recipe string
		refused                     bool
	}{
		{"unmatched", "registry.example/other:1", guardCatalog, installRecipe, true},
		{"missing reference", "", guardCatalog, installRecipe, true},
		{"matched", "registry.example/os:stable", guardCatalog, installRecipe, false},
		{"matched nvidia", "registry.example/os-nvidia:stable", guardCatalog, installRecipe, false},
		{"no catalog", "registry.example/other:1", "", installRecipe, false},
		{"catalog image chosen", "registry.example/other:1", guardCatalog, chosen, false},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			dir := t.TempDir()
			catalog := filepath.Join(dir, "images.json")
			if c.catalog != "" {
				if err := os.WriteFile(catalog, []byte(c.catalog), 0o644); err != nil {
					t.Fatal(err)
				}
			}
			probe := filepath.Join(dir, "probe.json")
			body, _ := json.Marshal(map[string]any{"protocol_version": 1,
				"live": map[string]any{"is_live": true, "live_image": c.live}})
			if err := os.WriteFile(probe, body, 0o644); err != nil {
				t.Fatal(err)
			}
			ran := filepath.Join(dir, "ran")
			writeStub(t, dir, "sudo", "#!/bin/sh\ncat >/dev/null\n: > "+ran+"\n")
			got := runCLIStdin(t, []string{pathWith(dir), fakeProbeEnv + "=" + probe,
				imagesPathEnv + "=" + catalog, "XDG_CONFIG_HOME=" + dir,
				"XDG_RUNTIME_DIR=" + t.TempDir(), "XDG_STATE_HOME=" + t.TempDir()}, c.recipe, "install")
			_, err := os.Stat(ran)
			if started := err == nil; started == c.refused {
				t.Errorf("fisherman started = %v, want %v\n%s", started, !c.refused, got.stderr)
			}
			if c.refused && (got.code != 1 || !strings.Contains(got.stderr, "has no entry in the image catalog")) {
				t.Errorf("code = %d, stderr = %q", got.code, got.stderr)
			}
			if !c.refused && got.code != 0 {
				t.Errorf("code = %d, stderr = %q", got.code, got.stderr)
			}
		})
	}
}

// The `catalog` answer tells the Source step the same. The packaged catalog
// does not count, and an operator recipe that names the image and its whole
// layout needs no catalog entry.
func TestCatalogAnswerSaysWhenTheLiveImageIsRefused(t *testing.T) {
	const full = `{"imgref": "registry.example/other:1", "composeFsBackend": false,
		"bootloader": "systemd", "filesystem": "xfs"}`
	cases := []struct {
		name, path, operator string
		refused              bool
	}{
		{"system catalog", "/etc/bootc-installer/images.json", "", true},
		{"packaged catalog", bundledCatalogs[0], "", false},
		{"no catalog", "", "", false},
		{"complete operator recipe", "/etc/bootc-installer/images.json", full, false},
		{"no imgref", "/etc/bootc-installer/images.json",
			strings.Replace(full, "imgref", "x", 1), true},
		{"no backend flag", "/etc/bootc-installer/images.json",
			strings.Replace(full, "composeFsBackend", "x", 1), true},
		{"no bootloader", "/etc/bootc-installer/images.json",
			strings.Replace(full, "bootloader", "x", 1), true},
		{"no filesystem", "/etc/bootc-installer/images.json",
			strings.Replace(full, "filesystem", "x", 1), true},
	}
	for _, c := range cases {
		catalog, err := parseCatalog([]byte(guardCatalog))
		if err != nil {
			t.Fatal(err)
		}
		answer := catalogAnswer(catalog, c.path, nil, "", Machine{}, "registry.example/other:1", []byte(c.operator))
		if answer["live_refused"] != c.refused {
			t.Errorf("%s: live_refused = %v, want %v", c.name, answer["live_refused"], c.refused)
		}
	}
}
