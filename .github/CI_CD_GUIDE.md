# CI/CD Guide — bootc-installer monorepo

Reference for every workflow in this repository, the release flow,
and the release qualification runbook. The narrative version of the release
flow is [`docs/RELEASE.md`](../docs/RELEASE.md); this page is the index.

---

## Branches

```
feature/xyz ──PR──▶ dev ──release-gate.yml (tests pass)──▶ v* tag ──▶ release.yml
```

- All PRs target `dev`, and merge through its merge queue (see below).
- There is no release branch. A release is a `v*` tag on `dev`.
- Bots push `[skip ci]` commits to `dev` (refreshed screenshots, refreshed
  walkthrough). Those pushes start nothing.

---

## Workflows

### Merge queue

A pull request runs the fast checks. The slow ones run once, in the merge
queue, on the pull request as it would merge: `e2e.yml`, the Flatpak builds
(`flatpak.yml`, `flatpak-frontends.yml`, `flatpak-gnome-rune.yml`),
`e2e-gnome-rune.yml` and the per-port tests of `cargo-test-gnome-rune.yml`.
To run one of them on a branch first, dispatch its workflow on the branch.

The ruleset of `dev` requires these checks, and each reports on `pull_request`
and `merge_group` (`tests/unit/test_merge_queue.py`):

`Build (production)`, `Flatpak gate`, `E2E`, `Unit Tests`,
`Shared contract version`, `Unit Tests (no display)`,
`UI Integration Tests (offscreen GTK)`, `Recipe compliance`,
`Frontend Flatpaks`, `Rune E2E`, `Rune Flatpaks`, `Rune Cargo Tests`.

`E2E`, `Frontend Flatpaks` and the three `Rune` checks stand for the jobs of
their workflow. On a pull request they are skipped, which passes, unless a job
before them failed.

### Validation (run on PRs or in the queue; most also on pushes to `dev`)

`release-gate.yml` calls `python-test.yml`, `go-test.yml`, `e2e.yml`,
`recipe-compliance.yml` and `validate-flatpak.yml` for a `dev` push.

| Workflow | Job names | Scope |
|---|---|---|
| `python-test.yml` | `Unit Tests (no display)`, `UI Integration Tests (offscreen GTK)` | GNOME frontend. Coverage gate `--cov-fail-under` is a ratchet; never lower it. |
| `go-test.yml` | `Unit Tests` | fisherman submodule: vet, tests, 20% coverage floor, race detector. |
| `flatpak.yml` | `Flatpak gate`, `Build (production)`, `Build (production, aarch64)`, `Build (devel)` | GNOME Flatpak bundles, kept as artifacts; a pull request checks only the manifests. On a `dev` push also refreshes the `latest-dev` **pre-release**. Also `workflow_call`, used by `release.yml`. |
| `flatpak-frontends.yml` | `kde / publish`, `cosmic / publish`, … | Build-only (`publish: false`) Flatpak of each imported frontend whose tree changed, x86_64. In the queue, not on the pull request. |
| `screenshots-gnome.yml` | `Screenshots (gnome)` | Renders every GNOME page under Xvfb, pixel audit, parity report. Commits to `docs/screenshots/` on `dev`. |
| `screenshots-kde.yml` | `Screenshots (kde)` | Same for `frontends/kde` (Fedora container, KF6). |
| `screenshots-cosmic.yml` | `Screenshots (cosmic)` | Same for `frontends/cosmic` (lavapipe). Only job that compiles the crate. |
| `screenshots-niri.yml` | `Screenshots (niri)` | Same for `frontends/niri` (PyQt6 offscreen, Quickshell stubs). |
| `screenshots-xfce.yml` | `Screenshots (xfce)` | Same for `frontends/xfce` (GTK3 under Xvfb), plus its pytest suite. |
| `screenshots-pantheon.yml` | `Screenshots (pantheon)` | Same for `frontends/pantheon` (GTK4 + Granite 7 under Xvfb), plus its pytest suite. |
| `ci-niri.yml` | `Go backend (niri)` | gofmt / vet / build / test for `frontends/niri/installer`. |
| `cargo-sources-cosmic.yml` | `cargo-sources matches Cargo.lock (cosmic)` | Offline cargo vendoring stays in sync with `Cargo.lock`. |
| `cargo-test-cosmic.yml` | `Cargo Tests (cosmic)` | `cargo test` for `frontends/cosmic`. The tests open no window; the e2e test is `#[ignore]`d and runs from `e2e.yml`. |
| `cargo-test-gnome-rune.yml` | `Cargo Tests (shared wizard)`, `Cargo Tests (gnome-rune)`, `Cargo Tests (kde-rune)`, `Cargo Tests (cosmic-rune)`, `Cargo Tests (niri-rune)`, `Cargo Tests (xfce-rune)`, `Cargo Tests (pantheon-rune)`, `cargo-sources matches Cargo.lock (rune)` | The frontends on Rune (not shipped) and the wizard they draw (`shared/wizard/`): format, lint, tests, a picture of every page and what a screen reader gets of it. Not run on `dev` pushes, so that it cannot hold up a release. A pull request runs the shared wizard, the format of every port and `cargo-sources`; the rest runs in the queue. |
| `flatpak-gnome-rune.yml` | `Flatpak (<frontend>-rune)`, `Flatpak pictures (<frontend>-rune)` | Builds the Flatpak of each of the six ports, x86_64, then pictures its pages from inside the sandbox: fails without the product logo or the desktop's icon theme of the host. Publishes nothing. In the queue and by hand only. |
| `e2e-gnome-rune.yml` | `E2E (<name>-rune)`, `E2E (install <name>-rune)` | What `e2e.yml` does, for each of the six ports to Rune, in the queue and by hand. |
| `e2e.yml` | `E2E (gnome)`, `E2E (kde)`, `E2E (cosmic)`, `E2E (niri)`, `E2E (xfce)`, `E2E (pantheon)`, `E2E (install <frontend>)` | The gate that proves the installers work: each frontend drives its real backend launch path to Done against the real fisherman's validation, then the recipe it produced is installed onto a loop disk and booted in QEMU. A pull request runs only `E2E gate`. See `shared/e2e/README.md`. |
| `recipe-compliance.yml` | `Recipe compliance (gnome)`, `(kde)`, `(cosmic)`, `(niri)`, `(xfce)`, `(pantheon)`, `Recipe compliance` | Drives each case in `shared/recipe/fixtures/compliance.json` through the recipe builder of each frontend and compares the recipes byte for byte. The GNOME job also sends each expected recipe to `fisherman validate --json --partial`. No path filter. See `shared/recipe/README.md`. |
| `browser-walkthrough.yml` | `Browser walkthrough (gnome)`, `(xfce)`, `(niri)` | Playwright walks every wizard page in a browser: GNOME and XFCE through GTK Broadway, Niri as a WebAssembly build. The `niri` leg is advisory (`continue-on-error`). See `shared/browser/README.md`. |
| `wasm-kde.yml` | `Build KDE frontend for wasm` | Build check: compiles `frontends/kde` with Qt for WebAssembly and Emscripten. Nothing is served yet. |
| `wasm-cosmic.yml` | `COSMIC wasm check (advisory)` | Compiles `frontends/cosmic` for `wasm32-unknown-unknown` against the forks pinned in `frontends/cosmic/web/cargo-patch.toml`. Advisory: the release gate does not call it, and on `dev` the job stays green with a warning. |
| `sbom.yml` | `SBOM (<frontend>)` | SPDX SBOM of the Flatpak of each frontend. A dry run on PRs and `dev` pushes that change an SBOM input. `release.yml` calls it and attaches the files to the release. |
| `validate-flatpak.yml` | `Validate Flatpak manifests` | GNOME manifests are well-formed with required fields. |
| `actionlint.yml` | `actionlint` | Workflow syntax. |
| `actions-security.yml` | `lockfile`, `zizmor` | `gh actions-lock --verify` against `.github/workflows/actions.lock`, and the zizmor security lint of the workflows. Runs on every PR. See `docs/RELEASE.md`, "Action pinning". |
| `nightly.yml` | — | Weekly test sweep of `dev`. |
| `drop-bot-review-requests.yml` | — | Stops CODEOWNERS review requests on bot PRs. |

### Documentation

| Workflow | What |
|---|---|
| `walkthrough.yml` | After any screenshot job on `dev` (and daily): downloads the latest green `gui-screenshots-<frontend>` artifact of every frontend, runs `shared/walkthrough/aggregate.py`, commits `docs/walkthrough/`. |

### Monitoring

| Workflow | Trigger | What |
|---|---|---|
| `published-freshness.yml` | daily 07:23 UTC; manual | Checks that each GHCR frontend tag contains the build that was last released (`shared/ci/published_freshness.py`). When a frontend is stale, the job fails and opens or updates one issue labelled `published-freshness`. It closes that issue when all frontends match again. |

### Release

| Workflow | Trigger | What |
|---|---|---|
| `release-gate.yml` | push to `dev`; manual | Calls the five release tests; when all succeed, tags the commit and dispatches `release.yml` on the tag. |
| `release.yml` | dispatch on a tag (from the gate); `v*` tag push; manual on a tag | Builds GNOME bundles via `flatpak.yml`, cuts the `vYYYY.MM.DD-<sha>` release marked `--latest`, verifies the `/releases/latest/download/` URLs, then publishes each changed frontend's Flatpak. |
| `publish-flatpak.yml` | `workflow_call` from release / frontends validation; manual | One frontend (the `frontend` input) → `ghcr.io/tuna-os/bootc-installer:<frontend>` and the tuna-os Flatpak remote, through `publish-oci.yml`. The per-frontend values are in `shared/ci/frontends.json`. It publishes only from a `v*` tag; with `publish` off it builds only, on any ref. |

---

## Release process

There is no manual release step. A `dev` push that passes the release tests
is tagged and released automatically. See
[`docs/RELEASE.md`](../docs/RELEASE.md) for the escape hatches (`force`,
releasing a specific commit, hotfix tags, rollback, pausing).

Release assets:

| Asset | Contents |
|---|---|
| `org.bootcinstaller.Installer.flatpak` | GNOME, production app id, x86_64 |
| `org.bootcinstaller.Installer-aarch64.flatpak` | GNOME, production app id, aarch64 (absent if that build failed) |
| `org.bootcinstaller.Installer.Devel.flatpak` | GNOME, devel app id, x86_64 |

The other four frontends are distributed through the tuna-os Flatpak remote
(`https://tunaos.org/flatpak/index/static`), not as release assets.

---

## Release qualification runbook

### Software-only (automated in CI; reproducible locally)

```bash
./QUALIFY_SOFTWARE.sh     # GNOME: manifests, unit + UI tests, fisherman tests, both Flatpaks
just capture              # GNOME screenshot walkthrough, as screenshots-gnome.yml runs it
just walkthrough          # cross-frontend parity page from the committed captures
```

The release tests must pass before `release-gate.yml` tags a commit; running them
locally is for diagnosing a red `dev`, not a step in releasing.

### Hardware-only checks (manual, not gated in CI)

| Check | How to test |
|-------|-------------|
| TPM2 LUKS enrolment | Install with `tpm2-luks` on real hardware; verify no password prompt on reboot |
| Recovery key display | Install with `tpm2-luks-passphrase`; confirm key shown and copyable in GUI |
| Passphrase fallback | Install with `luks-passphrase`; verify passphrase prompt on reboot |
| GRUB boot (XFS root) | Install with `filesystem=xfs`; verify GRUB loads from ext4 `/boot` |
| systemd-boot (btrfs/composefs) | Install with `composeFsBackend=true`; verify `bootctl status` clean |
| Offline ISO | Boot from live ISO with embedded OCI; verify install completes without internet |
| Post-reboot WiFi | Install on machine with saved WiFi; verify auto-reconnect after reboot |

The VM install matrix for the backend lives in `tuna-os/fisherman`
(`bootcrew-vm.yml`); the live-ISO smoke test for every frontend lives in
`tuna-os/tunaOS` (`installer-smoke.yml`).
