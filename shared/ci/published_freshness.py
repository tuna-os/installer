#!/usr/bin/env python3
"""Are both GHCR frontend architecture tags the build that was last released?

publish-oci.yml pushes each Flatpak to
ghcr.io/tuna-os/bootc-installer:<frontend> and
ghcr.io/tuna-os/bootc-installer:<frontend>-aarch64. This check reads
org.flatpak.subject from each public OCI image config and compares its source
commit with the last successful release.yml run. A subject without a
sha falls back to org.flatpak.timestamp.

The published commit need not be the release commit: release.yml only
republishes a frontend when files used to build it changed since its last
successful publish. `touches` applies that shipping-input rule. A published
commit must be released and either an ancestor of the successful release with
no intervening frontend input changes, or newer than it (a release is still
publishing, or a tag was republished by hand). Released changes not covered by
the tag are stale once the newest release run has completed; a queued or
running release is only noted.

Exit status: 0 everything is fresh, 1 something is stale, 2 the check itself
could not run. Run it locally from a clone that has origin/dev and the v* tags fetched:

    python3 shared/ci/published_freshness.py --git-dir .
"""

from __future__ import annotations

import argparse
import datetime as _dt
import json
import os
import re
import subprocess
import sys
import urllib.parse
import urllib.request
import urllib.error
from dataclasses import dataclass, field

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import frontend_table  # noqa: E402

REGISTRY_URL = "https://ghcr.io"
PACKAGE = "tuna-os/bootc-installer"
# The frontends and their app ids come from frontends.json, the table that
# publish-flatpak.yml publishes from, so the check cannot expect an app id
# that the publish does not use.
_TABLE = frontend_table.load()
FRONTENDS = tuple(_TABLE)
APP_IDS = {name: row["app-id"] for name, row in _TABLE.items()}
_SUBJECT_SHA = re.compile(r"\bBuilt from ([0-9a-f]{40})\b")
_GNOME_EXCLUDED = re.compile(
    r"^(frontends/|docs/|\.github/|\.tekton/|README\.md|[^/]+\.md$)"
)
# Not in any Flatpak: a frontend's docs (screenshots, walkthroughs, audits)
# and its markdown. Regenerated screenshots must not mark the build stale.
_FRONTEND_EXCLUDED = re.compile(r"^frontends/[^/]+/(docs/|(.*/)?[^/]+\.md$)")
_NON_SHIPPING = re.compile(r"(^|/)\.ste-budget$")
# What a frontend's Flatpak is built from outside its own tree. The XFCE and
# Pantheon manifests copy the bootc_shared package and the data files that the
# package reads (shared/python/bootc_shared/_data.py, FILES), so a change
# to one of them is a change to their Flatpaks.
# tests/unit/test_shared_python_package.py compares this with the manifest.
_SHARED_INPUTS = {
    "xfce": (
        "shared/python/bootc_shared/",
        "shared/account/groups.json",
        "shared/branding/copy-defaults.json",
        "shared/companion/form.html",
        "shared/client/python/varlink_client.py",
        "shared/progress/dry-run-transcript.ndjson",
        "shared/recipe/encryption-choices.json",
    ),
    "pantheon": (
        "shared/python/bootc_shared/",
        "shared/account/groups.json",
        "shared/branding/copy-defaults.json",
        "shared/companion/form.html",
        "shared/client/python/varlink_client.py",
        "shared/progress/dry-run-transcript.ndjson",
        "shared/recipe/encryption-choices.json",
    ),
}
# The four non-GNOME manifests build the fisherman submodule (shared/flatpak/
# fisherman.json, source ../../fisherman), so a bump of its gitlink is a change
# to each of their Flatpaks. The rule used to miss it: releasing the fisherman
# fix for guppy:xfce (tuna-os/fisherman#484) skipped Publish (xfce), and the
# live overlay kept installing the old bundle.
_FISHERMAN_PIN = ("fisherman", "shared/flatpak/fisherman.json")


# ---------------------------------------------------------------- pure logic


@dataclass
class Image:
    repo: str
    arch: str
    tags: list
    digest: str
    app_ref: str
    timestamp: int | None
    commit: str | None

    @property
    def app_id(self) -> str:
        parts = self.app_ref.split("/")
        return parts[1] if len(parts) > 1 else ""


@dataclass
class Verdict:
    frontend: str
    stale: bool
    reasons: list = field(default_factory=list)
    notes: list = field(default_factory=list)
    served: list = field(default_factory=list)


def parse_ghcr_image(frontend: str, config: dict, digest: str = "", tag: str | None = None) -> Image:
    """Extract the Flatpak source labels from one OCI image config."""
    labels = config.get("config", {}).get("Labels") or {}
    m = _SUBJECT_SHA.search(labels.get("org.flatpak.subject", ""))
    ts = labels.get("org.flatpak.timestamp")
    return Image(
        repo=PACKAGE,
        arch=config.get("architecture", ""),
        tags=[tag or frontend],
        digest=digest,
        app_ref=labels.get("org.flatpak.ref", ""),
        timestamp=int(ts) if ts and str(ts).isdigit() else None,
        commit=m.group(1) if m else None,
    )


def touches(frontend: str, paths) -> list:
    """The paths release.yml would count as a change to this frontend."""
    paths = [p for p in paths if p and not _NON_SHIPPING.search(p)]
    if frontend == "gnome":
        return [p for p in paths if not _GNOME_EXCLUDED.match(p)]
    prefixes = (f"frontends/{frontend}/", *_SHARED_INPUTS.get(frontend, ()))
    return [p for p in paths
            if (p.startswith(prefixes) and not _FRONTEND_EXCLUDED.match(p)) or p in _FISHERMAN_PIN]


def _short(sha):
    return (sha or "?")[:7]


def _when(ts):
    if ts is None:
        return "unknown time"
    return _dt.datetime.fromtimestamp(ts, _dt.timezone.utc).strftime("%Y-%m-%d %H:%M UTC")


def evaluate(frontend, images, released, history):
    """Decide whether one frontend is stale.

    released: {"sha", "tag_head", "latest_run": {"head_sha", "status",
    "conclusion"}} or released["sha"] None when no release run succeeded.
    history: an object with
      is_ancestor(a, b) -> bool | None (None: commit unknown here)
      changed(a, b)     -> list of paths
      last_change_time(frontend, sha) -> unix seconds | None
    """
    v = Verdict(frontend=frontend, stale=False)
    tag_arches = {
        frontend: "amd64",
        f"{frontend}-aarch64": "arm64",
    }
    current = [
        i for i in images
        if i.repo == PACKAGE and any(tag in tag_arches for tag in i.tags)
    ]
    v.served = current

    for tag, arch in tag_arches.items():
        tagged = [img for img in current if tag in img.tags]
        if not tagged:
            v.reasons.append(f"no `{PACKAGE}:{tag}` tag in GHCR")
        for img in tagged:
            if img.arch != arch:
                v.reasons.append(
                    f"`{PACKAGE}:{tag}` carries architecture `{img.arch}`, expected `{arch}`"
                )
            if img.app_id != APP_IDS[frontend]:
                v.reasons.append(
                    f"`{PACKAGE}:{tag}` ({img.arch}) carries `{img.app_ref}`, "
                    f"expected app id `{APP_IDS[frontend]}`"
                )

    rel = released.get("sha")
    if not rel:
        v.reasons.append("no successful release.yml run to compare against")
    else:
        bases = {rel}
        for img in current:
            base = _check_image(v, img, rel, released.get("tag_head"), history)
            if base:
                bases.add(base)
        # The pending check starts from the newest commit already served:
        # an image built after the last successful release (a release still
        # publishing, or a hand-dispatched publish) already covers
        # what it was built from.
        newest = [b for b in bases if all(history.is_ancestor(o, b) for o in bases)]
        _check_pending(v, released, newest[0] if newest else rel, history)

    v.stale = bool(v.reasons)
    return v


def _check_image(v, img, rel, head, history):
    """Check one served image; return its commit when it is newer than rel."""
    fe = v.frontend
    tag = next((tag for tag in img.tags if tag in (fe, f"{fe}-aarch64")), fe)
    label = f"`ghcr.io/{PACKAGE}:{tag}` ({img.arch})"
    if img.commit is None:
        # No sha in the subject: fall back to the build time.
        newest = history.last_change_time(fe, rel)
        if img.timestamp is None:
            v.reasons.append(f"{label} carries neither a source commit nor a build time")
        elif newest is not None and img.timestamp < newest:
            v.reasons.append(
                f"{label} was built {_when(img.timestamp)}, before the last {fe} "
                f"change released in {_short(rel)} ({_when(newest)}); the image "
                f"has no source commit for this image, so this is a time comparison"
            )
        return None
    if img.commit == rel:
        return None
    on_tag = history.is_ancestor(img.commit, head or rel)
    if on_tag is None:
        v.reasons.append(f"{label} was built from {_short(img.commit)}, which is not in this repository")
        return None
    if not on_tag:
        v.reasons.append(f"{label} was built from {_short(img.commit)}, which is not in a release")
        return None
    if history.is_ancestor(rel, img.commit):
        # Newer than the last successful release, and in a release tag.
        return img.commit
    diff = touches(fe, history.changed(img.commit, rel))
    if diff:
        sample = ", ".join(f"`{p}`" for p in diff[:3]) + (" ..." if len(diff) > 3 else "")
        v.reasons.append(
            f"{label} was built from {_short(img.commit)}; the release at "
            f"{_short(rel)} has {len(diff)} later {fe} file change(s) ({sample}) "
            f"that were never published"
        )
    return None


def _check_pending(v, released, base, history):
    fe = v.frontend
    rel, head = released.get("sha"), released.get("tag_head")
    if not head or head == base:
        return
    diff = touches(fe, history.changed(base, head))
    if not diff:
        return
    run = released.get("latest_run") or {}
    if run.get("head_sha") == head and run.get("status") != "completed":
        v.notes.append(
            f"newest tag {_short(head)} has {fe} changes; its release run is {run.get('status')}"
        )
        return
    if run.get("status") != "completed":
        v.notes.append(
            f"newest tag {_short(head)} has {fe} changes; a release run is {run.get('status')}"
        )
        return
    if run.get("head_sha") == head:
        why = f"its release run ended `{run.get('conclusion')}`"
    else:
        why = (
            f"no release run was started for it (the newest is for "
            f"{_short(run.get('head_sha'))})"
        )
    v.reasons.append(
        f"newest tag {_short(head)} has {len(diff)} {fe} file change(s) not yet "
        f"published (last successful release {_short(rel)}), and {why}"
    )


def render(verdicts, released, registry_url) -> str:
    stale = [v for v in verdicts if v.stale]
    lines = [
        "## Published Flatpak freshness",
        "",
        f"- registry: {registry_url}/{PACKAGE}",
        f"- newest tag: `{_short(released.get('tag_head'))}`",
        f"- last successful release.yml : `{_short(released.get('sha'))}`",
        "",
        "| frontend | state | served from |",
        "|---|---|---|",
    ]
    for v in verdicts:
        where = ", ".join(
            sorted({
                f"`{i.repo}:{tag}` {i.arch} {_short(i.commit)}"
                for i in v.served
                for tag in i.tags
            })
        ) or "nothing"
        lines.append(f"| {v.frontend} | {'**stale**' if v.stale else 'fresh'} | {where} |")
    lines.append("")
    for v in verdicts:
        if v.reasons or v.notes:
            lines.append(f"### {v.frontend}")
            lines.extend(f"- {r}" for r in v.reasons)
            lines.extend(f"- note: {n}" for n in v.notes)
            lines.append("")
    lines.append(
        f"**{len(stale)} of {len(verdicts)} frontends stale**: "
        + (", ".join(v.frontend for v in stale) if stale else "none")
    )
    return "\n".join(lines) + "\n"


# ------------------------------------------------------------ I/O adapters


class GitHistory:
    def __init__(self, git_dir):
        self.git_dir = git_dir

    def _git(self, *args, check=True):
        return subprocess.run(
            ["git", "-C", self.git_dir, *args], capture_output=True, text=True, check=check
        )

    def _known(self, sha):
        return self._git("cat-file", "-e", f"{sha}^{{commit}}", check=False).returncode == 0

    def rev_parse(self, ref):
        return self._git("rev-parse", "--verify", f"{ref}^{{commit}}").stdout.strip()

    def newest_release(self):
        """The nearest v* tag on dev: what was last released."""
        return self._git("describe", "--tags", "--abbrev=0", "--match", "v*",
                         "origin/dev").stdout.strip()

    def is_ancestor(self, a, b):
        if not (self._known(a) and self._known(b)):
            return None
        return self._git("merge-base", "--is-ancestor", a, b, check=False).returncode == 0

    def changed(self, a, b):
        return self._git("diff", "--name-only", a, b).stdout.split()

    def last_change_time(self, frontend, sha):
        # Newest commit up to `sha` whose own diff release.yml would count.
        log = self._git("log", "--format=%x00%ct", "--name-only", "-n", "500", sha).stdout
        for chunk in log.split("\x00")[1:]:
            head, _, rest = chunk.partition("\n")
            if touches(frontend, rest.split()):
                return int(head.strip())
        return None


def gh_api(path):
    out = subprocess.run(["gh", "api", path], capture_output=True, text=True, check=True)
    return json.loads(out.stdout)


def release_state(repo, tag_head):
    runs = gh_api(
        f"repos/{repo}/actions/workflows/release.yml/runs?per_page=50"
    ).get("workflow_runs", [])
    ok = next((r for r in runs if r.get("conclusion") == "success"), None)
    latest = runs[0] if runs else {}
    return {
        "sha": ok["head_sha"] if ok else None,
        "run_url": ok["html_url"] if ok else None,
        "tag_head": tag_head,
        "latest_run": {k: latest.get(k) for k in ("head_sha", "status", "conclusion", "html_url")},
    }


def _registry_json(url, token=None, accept="application/json"):
    headers = {"Accept": accept, "User-Agent": "bootc-installer-freshness"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=60) as resp:
        return json.load(resp)


def load_ghcr_token():
    scope = urllib.parse.quote(f"repository:{PACKAGE}:pull", safe=":")
    response = _registry_json(f"{REGISTRY_URL}/token?scope={scope}")
    token = response.get("token") or response.get("access_token")
    if not token:
        raise ValueError("GHCR did not return a pull token")
    return token


def load_ghcr_image(frontend, token, tag=None):
    endpoint = f"{REGISTRY_URL}/v2/{PACKAGE}"
    tag = tag or frontend
    accept = ", ".join((
        "application/vnd.oci.image.manifest.v1+json",
        "application/vnd.docker.distribution.manifest.v2+json",
    ))
    manifest_url = f"{endpoint}/manifests/{tag}"
    try:
        manifest = _registry_json(manifest_url, token, accept)
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise
    config = manifest.get("config")
    if not config or not config.get("digest"):
        raise ValueError(f"GHCR tag {tag!r} has no OCI image config")
    image_config = _registry_json(f"{endpoint}/blobs/{config['digest']}", token)
    return parse_ghcr_image(frontend, image_config, config["digest"], tag)


def load_ghcr_images():
    token = load_ghcr_token()
    images = []
    for frontend in FRONTENDS:
        for tag in (frontend, f"{frontend}-aarch64"):
            if image := load_ghcr_image(frontend, token, tag):
                images.append(image)
    return images


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--repo", default="tuna-os/bootc-installer")
    p.add_argument("--git-dir", default=".")
    p.add_argument("--released-ref",
                   help="the newest release (default: the nearest v* tag on origin/dev)")
    p.add_argument("--report", help="also write the markdown report here")
    p.add_argument("--json", help="also write the verdicts as JSON here")
    args = p.parse_args(argv)

    try:
        images = load_ghcr_images()
        history = GitHistory(args.git_dir)
        released = release_state(args.repo, history.rev_parse(args.released_ref or history.newest_release()))
    except Exception as exc:  # noqa: BLE001 - any failure here means "could not check"
        print(f"freshness check could not run: {exc}", file=sys.stderr)
        return 2

    verdicts = [evaluate(fe, images, released, history) for fe in FRONTENDS]
    report = render(verdicts, released, REGISTRY_URL)
    print(report, end="")
    if args.report:
        with open(args.report, "w", encoding="utf-8") as f:
            f.write(report)
    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            json.dump(
                {
                    "released": released,
                    "stale": [v.frontend for v in verdicts if v.stale],
                    "frontends": {
                        v.frontend: {"stale": v.stale, "reasons": v.reasons, "notes": v.notes}
                        for v in verdicts
                    },
                },
                f,
                indent=2,
            )
    return 1 if any(v.stale for v in verdicts) else 0


if __name__ == "__main__":
    sys.exit(main())
