package probe

import (
	"os"
	"path/filepath"
	"testing"
)

func TestSecureBoot(t *testing.T) {
	for _, tc := range []struct {
		name  string
		value []byte
		want  bool
	}{
		{"enforced", []byte{6, 0, 0, 0, 1}, true},
		{"off", []byte{6, 0, 0, 0, 0}, false},
		{"short", []byte{6, 0, 0, 0}, false},
		{"no variable", nil, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			p := &Prober{Root: t.TempDir()}
			if tc.value != nil {
				path := p.local(secureBootVar)
				if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
					t.Fatal(err)
				}
				if err := os.WriteFile(path, tc.value, 0o644); err != nil {
					t.Fatal(err)
				}
			}
			if got := p.SecureBoot(); got != tc.want {
				t.Fatalf("SecureBoot() = %v, want %v", got, tc.want)
			}
		})
	}
}
