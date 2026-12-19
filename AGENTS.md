See [CLAUDE.md](CLAUDE.md) for the developer and AI agent guide.

**Skills index:** [`docs/skills/INDEX.md`](docs/skills/INDEX.md) — engineering gotchas, architectural facts, composefs-native path layout, GTK testing patterns.
Workspace agent customizations are placed in `.agents/`.

## Working alongside Hive

This repository is worked by Hive, an automated agent fleet that claims
issues labelled `stage/010-actionable` + `approved-direction`. If you are
an agent that is not Hive, feed and unblock that pipeline rather than
running a parallel one. Canonical guidance:
<https://github.com/tuna-os/.github/blob/main/AGENTS.md#working-alongside-hive>

- Don't implement or open a PR covering a `stage/010-actionable` +
  `approved-direction` issue unless James explicitly directs you to;
  skip anything with a live `hive:claim`, `stage/020-claimed`, or
  `stage/030-pr-in-progress`.
- Shape Hive-ready issues (problem, evidence, scope, acceptance
  checklist) instead of writing parallel PRs, and never add
  `approved-direction` to your own filings — that is a human signal.
- An open PR covering an issue locks Hive out of it
  (`stage/040-covered-by-pr`), even if red or abandoned: land promptly
  or close it and release the issue. Resolve review threads promptly.
- Be CI-light: never re-run a full suite to check greenness (cancelled
  ≠ failed), don't push no-op branch updates, batch related changes.
- Label honestly (`epic` is never-claim; `stage/045-needs-decision`
  parks for a maintainer ruling) and don't strip Hive's `stage/*`,
  `agent/*`, or `hive/*` labels.
- Security-sensitive work (auth, crypto, canonicalisation,
  account-recovery, sec-check findings) stays human-gated: shape the
  issue, flag the risk, and stop.

## Keep docs and the website up to date

The canonical rules are in the
[AGENTS.md of tuna-os/tunaOS](https://github.com/tuna-os/tunaOS/blob/main/AGENTS.md).
Read the sections "Keep docs and the website up to date", "Program rules" and
"Evidence" there. This section gives the installer side.

A change to a page, a step, a screen, a feature or a backend call is not done
until the docs say so. Update them in the same PR. Or open a linked PR at once
and name it in the first PR.

| Fact | Where |
|---|---|
| What each frontend renders and offers | `docs/PARITY.md`. Its Features table is generated: edit `frontends/<name>/features.json`. |
| Page-by-page pictures | `docs/walkthrough/`. `shared/walkthrough/aggregate.py` builds it from the CI jobs. Do not edit it by hand. |
| README | This repository's `README.md` |
| Installer pages in the tunaOS docs | `docs/INSTALLER-FRONTENDS.md` and `installer-medium/docs/retire-path.md` in tuna-os/tunaOS |
| Install guide and its pictures | `docs/install-guide/` and `static/img/guide/` in tuna-os/docs |

When a screen of a frontend changes, take the guide pictures again from the e2e
run. Replace the old ones in tuna-os/docs. Never leave a picture that shows an
old screen.

## Program rules

- A claim counts only with a run id and with pictures that you opened. Mark each
  unproven item as unproven.
- A tunaOS run that builds a frontend from `frontend_ref` tests an unmerged
  frontend. It is never evidence for a promotion.
- A publish needs the owner's explicit OK. This covers `publish-flatpak.yml`,
  `publish-oci.yml`, `release.yml` and `promote.yml`.
- Never bypass a check. Never force-push. Never push to another agent's branch.
  Update a branch: merge `dev` into it. Use the merge queue to merge.
- Do not touch secrets, environments, signature keys or package visibility.
- Never post to another organization. Write the draft for the owner.
- Never raise `.ste-budget`. A test must not pin the text of a sentence.
- The home of fishermand is this repository. The old tuna-os/fisherman repository is
  read-only. Merge each PR that moves fishermand as a merge commit. A squash drops
  the commit that tunaOS pins with `fisherman_ref`.
- The test harness that all frontends share is `scripts/installer-e2e` in tuna-os/tunaOS.
- Do not use a folder on one machine as the source of truth. Use the pages in the
  repositories and the GitHub issues.
