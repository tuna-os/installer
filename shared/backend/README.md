# Backend selection

Two backends can do an install: `fishermand` over Varlink (`daemon`), and
the `fisherman` CLI with a recipe on stdin (`legacy`). This contract says
which one a frontend uses, and on which sockets. `cases.json` has the
cases. KDE, COSMIC, Niri, XFCE and Pantheon follow it, and a test in each
one runs the cases through its resolver.

The frontends on Rune (`<name>-rune/`) follow it in
`shared/wizard/`: with auto they use the daemon where its socket is.

GNOME has no daemon path. It reads the variables below, and it refuses to
start when they name `daemon`: it logs the reason and exits with status 2.
With auto it always uses `legacy`. It adopts the rest of this contract when
it gets a daemon path.

## The backend

A frontend reads these sources in this order. The first one that names a
backend wins.

| Source | Values | Status |
|---|---|---|
| `TUNA_INSTALLER_BACKEND` | `daemon`, `legacy` | the variable to use |
| `BOOTC_INSTALLER_BACKEND` | the same | deprecated alias |
| `--backend=` (XFCE and Pantheon) | the same | alias |
| `TUNA_USE_FISHERMAND` | `1` is `daemon`; another value says nothing | deprecated alias |

- `recipe` is an alias of `legacy`.
- Case, and spaces at the two ends, do not matter.
- An unset, empty or unknown value, and the word `auto`, name no backend.
  The frontend logs an unknown value and the name of its source.

When no source names a backend, the answer is **auto**:

1. When `TUNA_CAPTURE_DIR` is not empty, `legacy`. A capture renders
   fixtures and must not depend on the machine. Another harness sets
   `TUNA_INSTALLER_BACKEND=legacy`.
2. When a UNIX socket is at the path for `io.tunaos.Fisherman`, `daemon`. A
   regular file or a directory at that path is not a socket.
3. Else `legacy`.

## The sockets

`fishermand` has one socket for each interface: `io.tunaos.Fisherman`,
`io.systemd.SysInstall`, `io.systemd.CryptEnroll` and `io.systemd.Shutdown`.
The first line that applies gives the path. An empty variable is not set.

1. `TUNA_FISHERMAN_SOCKET` (deprecated alias: `TUNA_FISHERMAND_SOCKET`) is
   the path of the `io.tunaos.Fisherman` socket. For another interface, the
   path is the file with the name of the interface in the same directory,
   when it exists. Else that one socket serves all the interfaces, as the
   mock daemon does.
2. `FISHERMAND_SOCKET_DIR` (deprecated alias: `FISHERMAN_SOCKET_DIR`) is a
   directory. Each socket is in it, with the name of its interface.
   `fishermand --socket-dir` makes this layout.
3. The default is `/run/fisherman/io.tunaos.Fisherman`, and
   `/run/systemd/<interface>` for the other three.

One environment thus moves the five frontends with a daemon path to a mock
daemon:

```bash
fishermand --mock --scenario happy --socket-dir /tmp/fd &
export TUNA_INSTALLER_BACKEND=daemon FISHERMAND_SOCKET_DIR=/tmp/fd
```

## Implementations

| Frontend | Resolver | Test |
|---|---|---|
| XFCE, Pantheon | `shared/python/bootc_shared/backend.py` | `test_shared_cases` in `frontends/xfce/tests/test_daemon.py` and `frontends/pantheon/tests/test_daemon.py` |
| KDE | `frontends/kde/src/daemonclient.cpp` | `backendSharedCases` in `frontends/kde/tests/test_daemon.cpp` |
| Niri | `installer/daemon.go` | `TestBackendSharedCases` in `installer/daemon_test.go` |
| COSMIC | `src/fishermand.rs` | `the_backend_and_the_sockets_meet_the_shared_cases` in the same file |
| GNOME (refusal only) | `bootc_installer/utils/backend_support.py` | `tests/unit/test_gnome_backend_support.py` |
