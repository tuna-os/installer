---
name: bootc-installer
description: bootc-installer — GTK4/Adwaita Flatpak installer for bootc images. Dev setup, build loop, testing, CI/release, and dakota-iso integration. Load when working in tuna-os/bootc-installer.
---

# bootc-installer Skill

## Powerlevel

- **Level:** 2


Full dev, test, and release workflow for `tuna-os/bootc-installer`.

## When to Use

- Working in `~/src/bootc-installer` (`tuna-os/bootc-installer`)
- Adding or modifying a wizard step (defaults/, views/, windows/)
- Changing the fisherman Go backend (submodule at `fisherman/`)
- Debugging the install pipeline, progress parsing, or Flatpak sandbox
- Writing or fixing unit tests for GTK4 code without a display
- Building or deploying the GNOME Flatpak
- Working on the live-ISO integration with `dakota-iso`

## When NOT to Use

- The dakota BuildStream image — use `dakota-buildstream` / `dakota-add-package`
- Fisherman-only changes with no GUI impact — commit directly in the submodule
- Generic Python debugging not specific to this codebase

---

## Quick Commands

| Goal | Command |
|------|---------|
| Run unit tests | `cd ~/src/bootc-installer && pytest tests/unit/ -q` |
| Run UI tests (Xvfb) | `xvfb-run -a pytest tests/ui/ -q` |
| Run integration tests (root + QEMU) | `sudo FISHERMAN_BIN=/tmp/fisherman-test pytest tests/integration/ -v -s` |
| Lint | `python3 -m ruff check bootc_installer/ tests/` |
| Coverage report | `pytest tests/unit/ -q --cov=bootc_installer --cov-report=term-missing 2>&1 \| tail -5` |
| Dev loop | `./run-dev.sh` |
| Force rebuild | `./run-dev.sh --rebuild` |
| Run without rebuild | `./run-dev.sh --run` |
| Preview one screen | `./run-dev.sh --screen progress` |
| Tail debug log | `./run-dev.sh --logs` |
| Build Flatpak (ship) | `flatpak run org.flatpak.Builder --force-clean --user --install _build flatpak/org.bootcinstaller.Installer.json` |
| Build fisherman | `cd fisherman/fisherman && go build -o /var/tmp/fisherman-test ./cmd/fisherman/` |
| Lint fisherman | `cd fisherman/fisherman && go vet ./...` |
| Watch install log | `tail -F ~/.var/app/<app id>/.local/state/tuna-installer/install.log` (Flatpak; "Install log" below has the other cases) |

---

## Architecture

### Two-Component Model

```
Python GUI  →  wizard finals  →  Processor  →  recipe.json
                                                    ↓
                                    fisherman (Go, runs as root via pkexec)
                                         ↓
                                    disk install pipeline
```

### GUI: GNOME (GTK4/Adwaita)

Single variant: `org.bootcinstaller.Installer`. Entry point: `main.py`. Blueprint `.blp` files live in `gtk/`.

### fisherman Install Pipeline

The recipe sets which stages run: encryption, a data disk and TPM2 enrolment each add a stage. The [fisherman README](https://github.com/tuna-os/fisherman#readme) has the full stage table. This table shows the core stages.

| Step | Action |
|------|--------|
| 1 | Partition disk (the layout follows the boot stack, see below) |
| 2 | Format EFI (`mkfs.fat`) + `/boot` (`mkfs.ext4`) |
| 3 | LUKS setup (optional: `cryptsetup luksFormat` + `luksOpen`) |
| 4 | Format root (`mkfs.xfs` or `mkfs.btrfs`) |
| 5 | Mount at `/mnt/fisherman-target` |
| 6 | `bootc install to-filesystem` via `podman run --privileged` |
| 7 | Copy system Flatpaks, write hostname, WiFi/BT persistence, audio, OEM, caches |
| 8 | Finalize: fstrim → remount ro → fsfreeze/thaw |

**Partition layout.** The boot stack sets the layout (`autoLayout` in `fisherman/fisherman/cmd/fisherman/plan.go`):

- **GRUB2 (Bluefin, Bazzite):** 3-partition GPT (EFI + ext4 `/boot` + root), also for unencrypted installs. GRUB cannot read modern XFS (`nrext64`, `exchange`, `rmapbt`), so `/boot` must be ext4. `bootupctl` runs in a bwrap sandbox and needs the `/boot` UUID from a raw block device. It fails on a LUKS mapper.
- **systemd-boot (sealed composefs images such as Dakota):** 2-partition GPT (2 GiB FAT32 ESP + root). The kernel and initrd are on the ESP. The root partition has the architecture's root GPT type, so GPT auto-discovery finds it.
- **ZFS:** 2-partition GPT (1 GiB ESP + ZFS pool), booted with systemd-boot.

**Scratch space:** `/var/fisherman-tmp` (disk-backed, bind-mounted to `/var/tmp`). Never `/run/*` — that's tmpfs and too small for large OCI blobs.

### Flatpak Sandbox Constraints

- fisherman is staged to `~/.cache/bootc-installer/fisherman` by `_stage_fisherman_on_host()` in `progress.py`
- fisherman runs on the **host** via `flatpak-spawn --host pkexec <path>`
- Reboot uses `flatpak-spawn --host systemctl reboot` (see `done.py`)
- Install log: see the next section

### Install log

`$XDG_STATE_HOME/tuna-installer/install.log`. Flatpak sets that variable to a directory of the app, so the file is at:

- **In a Flatpak:** `~/.var/app/<app id>/.local/state/tuna-installer/install.log`. `shared/ci/frontends.json` has the app IDs; GNOME is `org.bootcinstaller.Installer`.
- **Native:** `~/.local/state/tuna-installer/install.log`.

The file keeps every run. Each run starts with a line that starts with `=== install started`; the recovery key is redacted. In GNOME, `fisherman_runner.LOG_PATH` is the path, `FishermanSession` writes the file, and code that reads or scrubs it uses `read_current_run()` or `scrub_current_run()`, so that it does not act on earlier runs.

**KDE does not follow this rule yet.** It writes one `install-<timestamp>.log` for each run in its application data directory: `~/.var/app/org.tunaos.InstallerKde/data/tuna-os/tuna-installer-kde/` in a Flatpak, `~/.local/share/tuna-os/tuna-installer-kde/` natively. Niri writes no log when it installs through `fishermand`. The "Install log" section of `shared/progress/README.md` is the contract, with the status of each frontend.

---

## Module Map

```
bootc_installer/
├── core/         disks.py, system.py, languages.py, keymaps.py, timezones.py
├── defaults/     disk.py, disk_plan.py, encryption.py, user.py, image.py,
│                 welcome.py, language.py, keyboard.py, timezone.py, conn_check.py,
│                 qr_companion.py
├── views/        progress.py, done.py, confirm.py, recovery_key.py
├── widgets/      page_header.py
├── windows/      main_window.py, dialog.py, dialog_credits.py,
│                 dialog_output.py, dialog_poweroff.py,
│                 window_cpu.py, window_ram.py, window_unsupported.py
├── layouts/      yes_no.py
├── utils/        processor.py, recipe.py, finals.py, builder.py,
│                 codec_check.py, phone_companion.py,
│                 run_async.py
├── gtk/          *.blp   (Blueprint UI files)
└── main.py       GTK4 entry point
```

**Key data flows:**
- `defaults/*.py` → `get_finals()` → `main_window.update_finals()` → `processor.py` → `recipe.json` → fisherman
- `FishermanSession` reads fisherman's stdout pipe and writes each line to the log with the recovery key redacted; `progress.py` feeds the lines to `bootc_shared.progress` (`shared/python/`) → `apply_progress_event()`
- `utils/recipe.py` (`RecipeLoader`) loads `recipe.json` with override priority: `/etc/bootc-installer/` > `$XDG_CONFIG_HOME/bootc-installer/` > bundled GResource

---

## Dev Loop

### First-time setup

```bash
cd ~/src/bootc-installer
git submodule update --init --recursive

# One-time full build via flatpak-builder (caches everything; ~5-10 min)
# Requires: flatpak run org.flatpak.Builder installed + GNOME 51 SDK/Platform
flatpak run org.flatpak.Builder \
  --ccache --force-clean \
  _build flatpak/org.bootcinstaller.Installer.Devel.json
```

### Daily dev loop

```bash
./run-dev.sh           # rebuild if .py/.blp/.xml changed, then launch (BOOTC_DEMO=1)
./run-dev.sh --rebuild # force full rebuild
./run-dev.sh --run     # skip rebuild, launch immediately
./run-dev.sh --screen progress  # preview a single screen
./run-dev.sh --logs    # tail debug log only (app keeps running)
```

`BOOTC_DEMO=1` calls `progress.start_demo()` — no fisherman, no disk touched.  
**Debug log (in --run sandbox):** `~/.var/app/org.bootcinstaller.Installer.Devel/cache/bootc-installer/installer-debug.log`

**How it works:** `run-dev.sh` calls `flatpak run org.flatpak.Builder --run _build manifest.json sh -c '... /app/bin/bootc-installer'`. The `--run` subcommand applies the manifest's `finish-args` (Wayland, host filesystem, etc.) but reads Python/UI files from the locally built `_build/`. No install step needed.

**After editing `.py` files:** `./dev.sh` detects the change and rebuilds the `bootc-installer` meson module only (other modules stay cached). Typically < 30 s.  
**After editing `.blp` files:** Same — blueprint compilation is part of the meson build, auto-triggered.  
**After editing fisherman:** `cd fisherman/fisherman && go build -o /var/tmp/fisherman-test ./cmd/fisherman/`

### PATH inside `flatpak-builder --run`

The default `PATH` in `--run` is `/app/go/bin:/usr/bin:/bin` — `/app/bin` is NOT included. Always call `bootc-installer` as `/app/bin/bootc-installer`, or prefix with `PATH=/app/bin:$PATH`.  
See `run-dev.sh` for the canonical invocation.

---

## Testing

### Test suite

```
tests/
├── unit/    719 tests, no display required (pytest tests/unit/ -q)
├── ui/      GTK integration tests (xvfb-run -a pytest tests/ui/ -q)
└── integration/  E2E fisherman install (root + QEMU/NBD; not in CI)
```

**CI gate:** `--cov-fail-under=51` (measuring 54%, 5468 stmts, 719 unit tests)  
**Ruff:** run before every commit — `python3 -m ruff check bootc_installer/ tests/`

### Key unit test files

| File | What it covers |
|------|----------------|
| `test_processor.py` | 185+ recipe assembly paths |
| `test_progress_parser.py` | `apply_progress_event`, `new_progress_state` (100%) |
| `test_recipe.py` | `RecipeLoader` (100%) |
| `test_builder.py` | `Builder` class (99%) |
| `test_disk.py` | `defaults/disk.py` pure logic |
| `test_encryption.py` | Passphrase strength, `get_finals` |
| `test_meson_sources.py` | Every `.py` listed in `meson.build` (regression guard) |
| `test_main_window.py` | `page.delta` getattr safety regression |
| `test_no_unreachable_modules.py` | Every module and Blueprint is reachable from the launcher (#312) |
| `test_disks.py` | Boot disk filtering |

### GTK unit testing without a display

GTK subclasses cannot be instantiated without a display. Use:

```python
def _build_gi_stubs():
    # Install sys.modules stubs for gi.repository.*
    ...

def _import_MyClass_fresh():
    _build_gi_stubs()
    sys.modules.pop("bootc_installer.defaults.mymodule", None)
    return importlib.import_module("bootc_installer.defaults.mymodule")

class TestMyClass(unittest.TestCase):
    def setUp(self):
        mod = _import_MyClass_fresh()
        self.obj = mod.MyClass.__new__(mod.MyClass)
        self.obj._MyClass__some_attr = ...       # name-mangled private attr
        self.obj.some_widget = MagicMock()       # mock child widgets
```

See `test_disk.py`, `test_encryption.py` for canonical examples.

**⚠️ GTK stub contamination:** Always call `_build_gi_stubs()` inside `_import_X_fresh()`, not once at module level — test files run alphabetically and earlier stubs bleed into later ones. See `PITFALLS.md` for the full pattern.

### Coverage gate ratchet

Never raise `--cov-fail-under` above the measured value:
```bash
pytest tests/unit/ -q --cov=bootc_installer --cov-report=term-missing 2>&1 | tail -5
```
Use the integer floor of the measured decimal (e.g. `47` for `47.57%`).

---

## fisherman Submodule Workflow

fisherman at `fisherman/` is a **separate git repo** (`tuna-os/fisherman`). Commits must land there first, then the parent pointer is updated.

```bash
# 1. Edit + commit in submodule
cd ~/src/bootc-installer/fisherman/fisherman
# ... make changes ...
go build ./cmd/fisherman/     # compile check
go vet ./...                  # lint
git add -A && git commit -m "fix: describe" && git push

# 2. Update pointer in parent repo
cd ~/src/bootc-installer
git add fisherman
git commit -m "chore: update fisherman submodule (describe)" && git push
```

CI uses `submodules: recursive` — always push both before opening a PR.

---

## CI / Releases

| Trigger | Job | Output |
|---------|-----|--------|
| Push to `dev` | `devel` | `org.bootcinstaller.Installer.Devel.flatpak` → `continuous-dev` release |
| Push to `prod` | `production` | `org.bootcinstaller.Installer.flatpak` → `continuous` release |
| `v*` tag | both | Flatpak attached to tagged GitHub release |
| Any push | `python-test.yml` | Unit (cov gate 51%) + UI (Xvfb) tests |

Branch strategy: `feature/xyz → dev → prod`. Never open PRs directly against `prod`.

### Pull-request checks and the tuna-os cluster (`.tekton/`)

Every pull-request check runs on GitHub (hybrid CI: fast gates on GitHub,
heavy builds on the cluster). From 2026-12-19 to 2026-12-21 most PR checks
ran through Pipelines-as-Code on the tuna-os k3s cluster (namespace
`pac-tuna-os`), but the cluster was contended and they queued far longer
than they ran:

| Check | Cluster (queue / run) | GitHub (run) |
|-------|-----------------------|--------------|
| `installer-go` / `-python` / `-recipe` | ~100-115 min median; python/recipe hit 40/50 min timeouts | 2-5 min |
| `installer-lint` | 43 min / 7.5 min | <1 min |
| `installer-screenshots` | 43 min / 7.5 min | 1-7 min per frontend |
| `installer-cosmic` | 15+ min, often cancelled before it ran | 1-3 min |
| `installer-flatpak` (pilot) | 15-45 min / 22.5 min | 3-4 min |

So on 2026-12-21 Go Tests, Python Tests, Recipe compliance and ci-niri.yml
(#632), then actionlint, cargo-sources, Validate Flatpak manifests, Cargo
Tests (cosmic) and the six screenshots-*.yml went back to `pull_request`
with their push filters (`tests/unit/test_ci_shared_path_filters.py` holds
the two equal), and `.tekton/{go,python,recipe,lint,cosmic,screenshots}.yaml`
were removed. The `tier-a` ruleset requires the GitHub job names.

What is left in `.tekton/` is the measured pilot of the privileged lanes:
`installer-e2e` (e2e.yml), `installer-flatpak` (flatpak.yml: Build
(production), Build (devel), Packaged GNOME host branding) and
`installer-flatpak-frontends` (flatpak-frontends.yml). They run only on
demand: comment `/pilot-e2e`, `/pilot-flatpak`, `/pilot-flatpak-frontends`
or `/pilot-all` on a pull request (`on-comment`, no `on-event`;
`tests/unit/test_tekton_privileged.py` holds that). The GitHub workflows
stay the required checks. Do not make the pilot checks required, and do not
put `on-event: [pull_request]` back on them while the cluster is contended:
each pull request then queues three heavy PipelineRuns that GitHub already
runs faster.

- PR runs use the `.tekton/` of `dev` (`pipelinerun_provenance:
  default_branch`): a PR cannot change its own CI, and a `.tekton` change
  takes effect once merged. To try one first, render it (`{{ revision }}` →
  a SHA, `metadata.name` → `generateName`) and `kubectl -n pac-tuna-os
  create -f` it.
- Each task clones from a git mirror on the `installer-ci-cache` PVC (bihar's
  link to GitHub is slow; a shallow clone is 50 MB). Path filters are the
  clone step's `FILTERS` (a forced or non-`pull_request` run, such as a
  `/pilot-*` comment run, runs every task); `tests/unit/test_tekton_privileged.py`
  holds flatpak-frontends' filters equal to its `changes` regex.
- Never set a step's `workingDir` inside the `fisherman` submodule: Tekton
  creates the directory first and the submodule checkout then fails. `cd`
  in the script.
- GitHub's runners are non-root; fisherman's loop-mount tests run (and fail
  unprivileged) as root, so the retired `installer-go` ran them as uid 1001.
- Privileged steps, and why: flatpak-builder's bubblewrap mounts `/proc`,
  which an unprivileged container's masked `/proc` refuses (a user-namespaced
  pod with an unmasked `/proc` would do, but Tekton's pod template has no
  `hostUsers`). E2E's `frontend` step attaches a loop device; its `install`
  step also mounts the host's `/dev` (the loop disk's partitions appear only
  there) and asks for `devices.kubevirt.io/kvm: 1` for QEMU. Clones are never
  privileged.
- Loop devices are the host's: every E2E step detaches its own on exit, and
  detaches any `/tmp/tuna-e2e*` loop whose backing file is deleted (left by a
  killed pod).
- Flatpak runtimes live in one system installation on the
  `installer-flatpak-cache` PVC (`FLATPAK_SYSTEM_DIR`), seeded from the
  gnome-51 builder image and updated from flathub at most daily per
  dependency set (one pod at a time installs; builds do not wait). Every
  frontend builds in the gnome-51 image; its runtime comes from that
  installation.
- E2E's podman pulls ghcr.io through the cluster's zot cache
  (`zot.registry-cache.svc.cluster.local:5000/ghcr.io`).
- E2E on the cluster needs two environment shims (in `.tekton/e2e.yaml`'s
  install step): a `chroot` wrapper that mounts `/proc` in the target and
  restores the SELinux labels of `/etc/{passwd,shadow,group,gshadow}`
  (the hosts enforce SELinux; containerd runs privileged pods as
  `unconfined_service_t`), and `DM_DISABLE_UDEV=1` kept through sudo for
  cryptsetup. Encrypted installs take a per-node lock (`fisherman-root` is a
  host-global mapper name).
- Only on GitHub: Build (production, aarch64) (no arm64 node), sbom.yml
  (the PR run is a dry run of the reusable workflow release.yml calls),
  browser-walkthrough.yml and the wasm-*.yml checks (not ported yet),
  actions-security (GitHub token).

**Note:** Some PRs (e.g. doc/config overhauls from maintainers) may target `main` directly. When merging PRs that target `main`, check CI manually — `python-test.yml` only triggers on `dev`/`prod`/merge queues, not `main`. Use `gh pr checks <N>` to verify.

---

## ISO Integration

The live ISO (`projectbluefin/dakota-iso`) fetches the installer from the GitHub release:
```bash
RELEASE_TAG="continuous"     # stable
RELEASE_TAG="continuous-dev" # dev
```

The ISO overrides branding at runtime via:
- `/etc/bootc-installer/images.json` — overrides bundled image catalog
- `/etc/bootc-installer/recipe.json` — overrides distro name, welcome text, imgref

`RecipeLoader` applies these at the three-level priority chain: `/etc/bootc-installer/` > `$XDG_CONFIG_HOME/bootc-installer/` > bundled GResource.

---

## Key Design Constraints

1. **3-partition GPT for GRUB2 installs**, also when unencrypted (GRUB ext4 + bootupctl UUID requirement). systemd-boot and ZFS installs use 2 partitions (ESP + root or pool).
2. **Scratch at `/var/fisherman-tmp`** — never `/run/*` (tmpfs, too small)
3. **`--skip-finalize` to bootc**: the finalize step does fstrim/remount ro/fsfreeze manually
4. **Flatpak archive sources only** — `"type": "archive"` with SHA256 in manifests; `git` sources fail in Flatpak sandbox (`safe.bareRepository=explicit`)
5. **GStreamer video deferred to `map` signal** — call `set_muted()`/`play()` only after the widget's `map` signal fires to avoid `GstPlayer` CRITICAL errors
6. **meson.build sources list** — every new `.py` file must be added to its subpackage's `sources = [...]` in `meson.build` or the Flatpak will fail with `ModuleNotFoundError` (caught by `test_meson_sources.py`)

---

## Key Quality Findings (2026-06-10 audit)

| Area | Finding |
|---|---|
| `conn_check.py` | Never check `github.com`; probe `ghcr.io:443` then `8.8.8.8:53` via socket — github.com is blocked in corporate/geo-filtered envs |
| `fisherman checkRequiredTools` | Must include ALL tools used anywhere in the pipeline — `systemd-cryptenroll` was missing for TPM2; disk wiped before failure surfaced |
| Python escape sequences | Raw strings required for any `\|` in string literals (`keyboard.py` had `"Czech (with <\|> key)"` → `SyntaxError` in Python 3.14+) |
| composefs user creation | `CreateUser` uses `root=sysroot` for composefs-native; correct path is `ComposeFsDeployEtcDirFn`. Latent — no current images use composefs+user creation but will matter when they do |
| Dead code (resolved) | `keyboard.py`, `language.py`, `timezone.py` + core helpers removed in PR #194. Never registered in `builder.py`; keyboard/language/timezone were never applied during install. |
| Loop devices in k8s pods | `BLKRRPART` ioctl fails in containers; fisherman's `loopRescan()` doesn't create partition nodes in Argo pods — test infra limitation only, not a real-install bug |
| `DefaultDeploymentDir` never tested | `DeploymentDirFn` was mocked in every test; `DefaultDeploymentDir` itself was never called. `ostree admin --print-current-dir` always exits 1 on a freshly-installed target → fatal crash on every real install. Fixed in v2.7.4 with glob fallback. See PITFALLS.md. |

## Pitfalls Reference

For detailed GTK testing patterns, stub contamination, Gio patching, ruff gotchas, conn_check socket pattern, TPM2 preflight rules, and loop device container limitations:

```bash
cat ~/src/bootc-installer/docs/skills/PITFALLS.md
```
