> **Part of the [bootc-installer monorepo](../../README.md).** CI for this
> tree lives in the root `.github/workflows/` (`screenshots-pantheon.yml`,
> `publish-flatpak.yml`); releases follow [`docs/RELEASE.md`](../../docs/RELEASE.md).

# Pantheon installer: GTK4 + Granite 7 frontend for fisherman

Python/PyGObject wizard for elementary OS Pantheon that drives the
[fisherman](https://github.com/tuna-os/fisherman) bootc install backend. It
looks like an elementary app (Granite 7 header labels, placeholders and
message dialogs, 12 px / 6 px spacing, the system accent and dark style) and
runs the same flow as the XFCE and GNOME frontends. See [`DESIGN.md`](DESIGN.md)
for the look and [`AGENTS.md`](AGENTS.md) for the rules of this tree.

> **Not for AppCenter.** AppCenter forbids code, art, docs and packaging that
> a generative AI wrote. A coding assistant wrote parts of this frontend
> (the commits carry an `Assisted-by:` trailer), so it is not intended for
> AppCenter submission and its metainfo is not written for AppCenter review.
> It ships through this repository's own Flatpak and OCI channel
> (`ghcr.io/tuna-os/bootc-installer:pantheon`, [docs/RELEASE.md](../../docs/RELEASE.md)).

## Flow

Welcome (a choice between installing and trying the live system) → Language,
Keyboard and Time zone (each its own screen, nothing is picked until a person
picks) → Network (when the install downloads the image) → Source (image catalog
with search, offline tags, "install this system" on live media) → Destination
→ Wipe or free space → Disk encryption (filesystem under Advanced) → Identity
(hostname and account) → Confirm (install plan, source check, connectivity gate)
→ Progress (with Cancel) → Recovery key → Done.

- A machine below the minimum does not get the wizard. A RAM, CPU or UEFI
  gate shows first, with Continue anyway or Power off.
- The image catalog follows `shared/catalog/README.md`.
- The account password is typed two times; each secret field can be revealed.
  The account gets the groups of `shared/account/groups.json`.
- Cancel on the progress page asks first, and a window close during an install
  asks too. A cancelled install gets its own page.
- `--autoinstall RECIPE_JSON` skips the wizard; fisherman validates the recipe
  first.

Live media and offline images are fisherman's facts (`fisherman probe --json`).
The recipe is built in memory and goes to `fisherman -` on stdin; it is never
written to a file.

## Run (development)

Granite 7 is a GObject-introspection dependency, with GTK 4:

```bash
# Ubuntu / Debian
sudo apt install python3-gi gir1.2-gtk-4.0 gir1.2-granite-7.0
# Fedora
sudo dnf install python3-gobject gtk4 granite-7
./tuna-installer-pantheon
```

On a computer without elementary OS the installer still runs; it shows the
Pantheon widgets in the system theme.

## Backends

`TUNA_INSTALLER_BACKEND` selects the backend: `daemon` (`fishermand` over
Varlink), `legacy` (the `fisherman` CLI) or `auto`. `auto` is the default: it
uses the daemon when its socket is there. The rule, the aliases and the
socket variables are the same in each frontend:
[shared/backend](../../shared/backend/README.md).

## Testing

```bash
python3 ../../shared/ci/frontend_tests.py pantheon     # from the repository root
xvfb-run -a python3 -m pytest tests/ -q -p no:cacheprovider --ignore=tests/gui
xvfb-run -a python3 tests/gui/capture-screens.py docs/screenshots
```

The tests need the GTK 4 and Granite 7 typelibs. `frontend.json` guards each
command with `requires`, so a computer without them skips the command and
names the missing piece.

## Flatpak

The runtime is `org.gnome.Platform`, with Granite 7 built as a module. The
reasons, and why it is not `io.elementary.Platform`, are in `AGENTS.md`.

```bash
git -C ../.. submodule update --init fisherman
flatpak-builder --user --install --force-clean build \
  flatpak/org.tunaos.InstallerPantheon.json
flatpak run org.tunaos.InstallerPantheon
```

## License

GPL-3.0-or-later
