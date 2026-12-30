# Niri frontend roadmap

**Last updated**: 2026-12-30

This frontend (Quickshell QML and a Go backend) is one of five in the `tuna-os/bootc-installer`
monorepo. It has no plan of its own. The plan for all five is the root
[ROADMAP.md](../../ROADMAP.md).

The repository `tuna-os/tuna-installer-niri` does not exist any more. An issue
number in this file is an issue in `tuna-os/bootc-installer`.

The backend job in `ci-niri.yml` builds the mock `fishermand` and runs
`TestDaemonIntegration` against it, failing on a skip. The bonito:niri cell
passed all seven image-installer stages (tuna-os/tunaos#5879, run 52116840296).
`screenshots-niri.yml` requires a frame of every page of
`frontends/niri/ui/installer.qml`, including the failed install. It renders them
with stubs, not under real niri. `screenshots-niri-gpu.yml` (dispatch only)
captures the successful install path under real niri and Quickshell on a GPU.

The page-by-page test of #445 is done: `frontends/niri/tests/e2e/pages_mock.py`
runs in `ci-niri.yml`. It drives the real QML and backend against the mock
`fishermand`, and it walks every page of
`frontends/niri/ui/installer.qml`. The mock always reports live media, so the
welcome page is walked only in its live form.

The accessibility items are tracked as follow-up issues of #445:

- High contrast: `frontends/niri/ui/Theme.qml` has one dark palette.
- Scaling: the font sizes are fixed, with no text-size setting and no scaling
  test.
- Screen reader names: `frontends/niri/ui/DTextField.qml` and its uses set none,
  and N-11 in `frontends/niri/docs/HIG-AUDIT.md` lists more gaps.
- AT-SPI: `frontends/niri/docs/harness.md` still records exposure as unchecked,
  so it names nothing that the shared harness can rely on.

## Where to look

| Topic | Document |
|---|---|
| The plan for the monorepo | [ROADMAP.md](../../ROADMAP.md) |
| The move from the old repository, and the issues that were open then | [docs/MIGRATION.md](../../docs/MIGRATION.md) |
| The path from `dev` to `prod`, and how the Flatpak ships | [docs/RELEASE.md](../../docs/RELEASE.md) |
| The contracts that all five frontends share | [shared/](../../shared/) |
| The screens of all five frontends, with the parity matrix | [docs/walkthrough/](../../docs/walkthrough/README.md) |
| What each frontend renders and does | [docs/PARITY.md](../../docs/PARITY.md) |
| The rules for this tree | [AGENTS.md](AGENTS.md) |

## Open items for this frontend

The tracker is the source of truth. This list is a snapshot from 2026-11-10.

| Issue | Gap |
|---|---|
| #291 | The Session step blocks the wizard when `localectl` or `timedatectl` fails, and can change the keymap |
| #289 | Off live media, the frontend ignores the branding `default_image` |
| #295 | The account password has no reveal toggle |
| #298 | The Flatpak cannot see a host catalog in `/etc/bootc-installer` |
| #290 | The Flatpak builds fisherman, but does not stage it or verify its SHA256 |
| #301 | The connectivity check does not block, and it probes a different host |
| #299 | Cancel does not ask first, and the result page reports a cancel as a failure |
| #288 | The default for `needs_user_creation` is not the same in every frontend |
| #296 | The catalog's Flatpak list for an image does not reach the recipe |
| #297 | `nvidia_imgref`, `flatpak_var_path` and `targetImgref` from the catalog do not all reach the recipe |
| #302 | The first account is only in `wheel` |

When you close one of these issues, remove its row.
`tests/unit/test_frontend_roadmaps.py` examines this file.
