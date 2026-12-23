package main

// `backends` in ../frontend.json says what this frontend asks of each
// backend (#684, shared/README.md, "What each frontend declares"). These
// tests hold the code to that declaration, and show that a refused operation
// gives its reason: the daemon backend never runs the fisherman CLI.
// They need no daemon. A pass here is not evidence of a native install.

import (
	"encoding/json"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"
)

// fakeFishermanEnv makes the child process of runCLI resolve to a fake
// fisherman (TestMain): the path of a script, with its log at <path>.log.
const fakeFishermanEnv = "GO_TEST_FAKE_FISHERMAN"

// useFakeFisherman records each resolve, which in a Flatpak also stages.
func useFakeFisherman(path string) {
	resolveFisherman = func() (Fisherman, error) {
		log, err := os.OpenFile(path+".log", os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o600)
		if err != nil {
			return Fisherman{}, err
		}
		defer log.Close()
		if _, err := log.WriteString("resolve\n"); err != nil {
			return Fisherman{}, err
		}
		return Fisherman{Path: path}, nil
	}
}

func declaredBackends(t *testing.T) map[string][]string {
	t.Helper()
	data, err := os.ReadFile(filepath.Join("..", "frontend.json"))
	if err != nil {
		t.Fatal(err)
	}
	var meta struct {
		Backends map[string][]string `json:"backends"`
	}
	if err := json.Unmarshal(data, &meta); err != nil {
		t.Fatal(err)
	}
	return meta.Backends
}

// backendSources is the Go code of this package without its tests.
func backendSources(t *testing.T) string {
	t.Helper()
	files, err := filepath.Glob("*.go")
	if err != nil {
		t.Fatal(err)
	}
	var all strings.Builder
	for _, name := range files {
		if strings.HasSuffix(name, "_test.go") {
			continue
		}
		data, err := os.ReadFile(name)
		if err != nil {
			t.Fatal(err)
		}
		all.Write(data)
	}
	return all.String()
}

func sameSet(got map[string]bool, want []string) bool {
	if len(got) != len(want) {
		return false
	}
	for _, name := range want {
		if !got[name] {
			return false
		}
	}
	return true
}

var (
	daemonMethod = regexp.MustCompile(`"io\.tunaos\.Fisherman\.(\w+)"`)
	// The first argument of each fisherman command line: a literal, the
	// first string of an append, or the name of an argument list.
	cliArgv = regexp.MustCompile(`\.Argv\((?:append\(\[\]string\{)?(?:"([^"]*)"|(\w+)\.\.\.)?`)
	argList = `var %s = \[\]string\{"([^"]*)"`
)

func TestBackendDaemonMethodsAreTheDeclaredOnes(t *testing.T) {
	used := map[string]bool{}
	for _, m := range daemonMethod.FindAllStringSubmatch(backendSources(t), -1) {
		used[m[1]] = true
	}
	if want := declaredBackends(t)["daemon"]; !sameSet(used, want) {
		t.Errorf("the code calls %v, frontend.json declares %v", used, want)
	}
}

func TestBackendCLIOperationsAreTheDeclaredOnes(t *testing.T) {
	code := backendSources(t)
	used := map[string]bool{}
	for _, m := range cliArgv.FindAllStringSubmatch(code, -1) {
		operation := m[1]
		if m[2] != "" {
			list := regexp.MustCompile(strings.Replace(argList, "%s", m[2], 1)).FindStringSubmatch(code)
			if list != nil {
				operation = list[1]
			}
		}
		if operation == "" {
			t.Errorf("cannot tell which operation %q runs", m[0])
			continue
		}
		used[operation] = true
	}
	// `fisherman -` has its own command line, with the escalation.
	if strings.Contains(code, ".InstallArgv(") {
		used["install"] = true
	}
	if want := declaredBackends(t)["legacy"]; !sameSet(used, want) {
		t.Errorf("the code runs %v, frontend.json declares %v", used, want)
	}
}

// backendCommands are the commands that ask a backend for something, with
// what the QML writes on stdin.
var backendCommands = []struct {
	command, stdin string
	// The first argument that the fake fisherman gets on the legacy
	// backend; "" for a command that runs no fisherman there.
	legacy string
	// The exit code and the reason on the daemon backend.
	code   int
	reason string
}{
	{"discover-disks", "", "probe", 1, "fishermand"},
	{"validate", `{"hostname": "tuna"}`, "validate", 2, "fishermand"},
	{"install", `{"disk": "/dev/vdz", "filesystem": "xfs", "image": "example.org/os:latest", "encryption": {"type": "none"}}`, "-", 1, "fishermand"},
	{"cancel", "", "", 1, "fishermand"},
	{"plan", `{"disk": "/dev/vdz"}`, "plan", 2, "the daemon backend has no install plan"},
	{"source-check", `{"source": "example.org/os:latest"}`, "probe", 2, "the daemon backend has no source check"},
	{"source-check", `{"source": ""}`, "", 2, "the daemon backend has no source check"},
}

// backendEnv is the environment of one run on `backend`, with a fake
// fisherman and a socket directory that has no socket. calls gives what the
// fake recorded.
func backendEnv(t *testing.T, backend string) (env []string, calls func() string) {
	t.Helper()
	dir := t.TempDir()
	fake := filepath.Join(dir, "fisherman")
	record := "#!/bin/sh\nfor last; do :; done\necho \"run $1 $last\" >> '" + fake + ".log'\n"
	writeStub(t, dir, "fisherman", record)
	// The install goes through the escalation.
	writeStub(t, dir, "pkexec", record)
	writeStub(t, dir, "sudo", record)
	env = []string{
		pathWith(dir), fakeFishermanEnv + "=" + fake,
		daemonEnvBackend + "=" + backend, daemonEnvBackendAlias + "=", daemonEnvFlag + "=",
		daemonEnvCapture + "=", daemonEnvSocket + "=", daemonEnvSocketAlias + "=",
		daemonEnvSocketDir + "=" + dir, daemonEnvSocketDirAlias + "=", fakeProbeEnv + "=",
		"XDG_STATE_HOME=" + dir, "XDG_RUNTIME_DIR=" + dir,
	}
	return env, func() string {
		data, err := os.ReadFile(fake + ".log")
		if err != nil && !os.IsNotExist(err) {
			t.Fatal(err)
		}
		return string(data)
	}
}

func TestBackendDaemonNeverRunsTheCLI(t *testing.T) {
	for _, c := range backendCommands {
		t.Run(c.command, func(t *testing.T) {
			env, calls := backendEnv(t, "daemon")
			got := runCLIStdin(t, env, c.stdin, c.command)
			if got.code != c.code || !strings.Contains(got.stderr, c.reason) {
				t.Errorf("exit %d, stderr %q; want exit %d and %q", got.code, got.stderr, c.code, c.reason)
			}
			if got.stdout != "" {
				t.Errorf("stdout = %q, want no answer", got.stdout)
			}
			if ran := calls(); ran != "" {
				t.Errorf("the daemon backend used the fisherman CLI:\n%s", ran)
			}
		})
	}
}

// The control of the test above: on the legacy backend the same commands do
// reach the fake fisherman.
func TestBackendLegacyRunsTheCLI(t *testing.T) {
	for _, c := range backendCommands {
		if c.legacy == "" {
			continue
		}
		t.Run(c.command, func(t *testing.T) {
			env, calls := backendEnv(t, "legacy")
			runCLIStdin(t, env, c.stdin, c.command)
			ran := calls()
			if !strings.Contains(ran, "resolve\n") ||
				!slices.ContainsFunc(strings.Split(ran, "\n"), func(line string) bool {
					words := strings.Fields(line)
					return len(words) > 1 && words[0] == "run" && slices.Contains(words[1:], c.legacy)
				}) {
				t.Errorf("fisherman was not asked for %q:\n%s", c.legacy, ran)
			}
		})
	}
}

// An operation that is not in the declaration is no command here.
func TestBackendUndeclaredOperationsAreRefused(t *testing.T) {
	for _, backend := range []string{"legacy", "daemon"} {
		for _, operation := range []string{"verify", "diagnostics"} {
			if slices.Contains(declaredBackends(t)[backend], operation) {
				t.Fatalf("%s is declared now; test it with the other commands", operation)
			}
			env, calls := backendEnv(t, backend)
			got := runCLI(t, env, operation)
			if got.code == 0 || !strings.Contains(got.stderr, "Unknown command: "+operation) {
				t.Errorf("%s, %s: exit %d, stderr %q", backend, operation, got.code, got.stderr)
			}
			if ran := calls(); ran != "" {
				t.Errorf("%s, %s ran fisherman:\n%s", backend, operation, ran)
			}
		}
	}
}

// A capture gives the source check a probe file. That works on each backend.
func TestBackendSourceCheckReadsTheFakeProbe(t *testing.T) {
	for _, backend := range []string{"legacy", "daemon"} {
		env, calls := backendEnv(t, backend)
		env = append(env, fakeProbeEnv+"="+writeFakeProbe(t, false))
		got := runCLIStdin(t, env, `{"source": "example.org/os:latest"}`, "source-check")
		if got.code != 0 || !strings.Contains(got.stdout, `"check"`) {
			t.Errorf("%s: exit %d, stdout %q, stderr %q", backend, got.code, got.stdout, got.stderr)
		}
		if ran := calls(); ran != "" {
			t.Errorf("%s: the fake probe ran fisherman:\n%s", backend, ran)
		}
	}
}

// The confirm page starts neither command on the daemon backend, so the user
// sees no section that stays at "checking" and no blocked Install.
func TestBackendDaemonConfirmPageStartsNoCLICheck(t *testing.T) {
	qml := readQML(t)
	body := func(name string) string {
		_, rest, ok := strings.Cut(qml, "    function "+name+"() {\n")
		text, _, end := strings.Cut(rest, "\n    }\n")
		if !ok || !end {
			t.Fatalf("installer.qml has no function %s", name)
		}
		return text
	}
	for _, c := range []struct{ function, guard, start string }{
		{"startSourceCheck", "root.sourceVisible = !root.daemonMode && (req.source !== \"\" || req.live_root)\n" +
			"        if (!root.sourceVisible)\n            return\n", "sourceProc.running = true"},
		{"startPlan", "if (root.daemonMode || root.selectedDisk.path === undefined || !root.sourceReady)\n" +
			"            return\n", "planProc.running = true"},
	} {
		text := body(c.function)
		guard, start := strings.Index(text, c.guard), strings.Index(text, c.start)
		if guard < 0 || start < guard {
			t.Errorf("%s does not stop on the daemon backend before %q:\n%s", c.function, c.start, text)
		}
	}
	if !strings.Contains(qml, "visible: root.sourceVisible\n") {
		t.Error("the source check section does not follow sourceVisible")
	}
}

// varlink/varlink.go is a copy of the shared client: only the comment above
// it is different.
func TestBackendVarlinkClientIsTheSharedOne(t *testing.T) {
	shared, err := os.ReadFile(filepath.Join("..", "..", "..", "shared", "client", "go", "varlink.go"))
	if err != nil {
		t.Fatalf("shared client not available: %v", err)
	}
	copied, err := os.ReadFile(filepath.Join("varlink", "varlink.go"))
	if err != nil {
		t.Fatal(err)
	}
	header, _, _ := strings.Cut(string(shared), "\n")
	_, rest, ok := strings.Cut(string(copied), header+"\n")
	if !ok || header+"\n"+rest != string(shared) {
		t.Error("installer/varlink/varlink.go differs from shared/client/go/varlink.go: copy the change")
	}
}
