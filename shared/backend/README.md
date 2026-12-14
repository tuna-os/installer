# Installer backend: daemon or legacy

`cases.json` holds the cases that pin backend selection. `resolver.py` is
the reference. It takes an env map and one probe result (is the socket
path a UNIX socket?), and returns `daemon` or `legacy`. It does no I/O.

## The tiers

The first tier that decides wins:

1. Explicit. `TUNA_INSTALLER_BACKEND` if present, else
   `BOOTC_INSTALLER_BACKEND` if present. Presence counts even when the
   value is empty. Trim spaces and use lower case: `daemon` gives
   `daemon`; `legacy` and `recipe` give `legacy`. The values `auto`, empty
   and unknown abstain. They also block the other alias: the two variables
   are one tier. The next tier then decides. A value that is not `auto`
   and not empty is logged as unknown.
2. Capturing. `TUNA_CAPTURE_DIR` present gives `legacy`.
3. Fishermand flag. `TUNA_USE_FISHERMAND` exactly `1` gives `daemon`.
4. Auto. `daemon` if the socket path is a UNIX socket, else `legacy`.

## Socket path

`resolve_socket(env, interface, sibling_exists)` gives the socket path:

- A single-socket env wins: `TUNA_FISHERMAN_SOCKET`, alias
  `TUNA_FISHERMAND_SOCKET`.
- Else a dir env wins: `FISHERMAND_SOCKET_DIR`, alias
  `FISHERMAN_SOCKET_DIR`.
- Else the default dir: `/run/fisherman` for `io.tunaos.Fisherman`,
  `/run/systemd` for other interfaces.
- For a non-main interface, a sibling socket next to the single-socket
  path wins when it exists.
- Empty socket env values count as absent. This differs from the backend
  variables, where presence counts.

GNOME has no daemon path yet. It adopts this contract when it gets one.

## Tests

`cases` in `cases.json` gives an env, a probe result, and the backend.
`socket_cases` gives an env, an interface, a sibling flag, and the path.
`tests/unit/test_shared_backend.py` runs each case against the reference.

A frontend (KDE, Niri, COSMIC, XFCE) implements the same tiers in its own
language. It does not copy the order from this page by hand: its test reads
`cases.json` and fails when its copy of the rules changes.