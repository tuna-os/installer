# AGENTS.md — the terminal frontend

`README.md` says what the TUI shows and how to build it. It is its own Go
module; its path is still `github.com/tuna-os/fisherman/tui`.

```bash
cd tui
go vet ./... && go test ./...
```

- The TUI has no copy of fisherman's rules: disks come from `fisherman probe
  --json` and field checks from `fisherman validate --json --partial -`.
- The recipe holds the passphrases. Pipe it to `fisherman -`; do not write it
  to a file or put it in the arguments.
- `internal/tui/realbackend_test.go` builds `fisherman/fisherman` from this
  tree.
