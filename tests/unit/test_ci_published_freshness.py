"""shared/ci/published_freshness.py — is the published Flatpak what was last released?

Issue #158: kde, cosmic, niri and xfce were served from the orphaned
pre-migration index entries tuna-os/tuna-installer-*, and nothing failed.
The fixtures below use the OCI config labels read from GHCR.
"""

import os
import sys
import urllib.error

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(REPO, "shared", "ci"))
import published_freshness as pf  # noqa: E402

REL = "1" * 40  # head of the last successful release.yml run
OLD = "2" * 40  # an older released commit
HEAD = "3" * 40  # newest tag
FOREIGN = "9" * 40  # a commit from a deleted pre-migration repo
BRANCH = "4" * 40  # a commit in this repository that was never released


def oci_config(frontend, arch="amd64", commit=REL, ts=1_790_000_000):
    flatpak_arch = {"amd64": "x86_64", "arm64": "aarch64"}[arch]
    labels = {
        "org.flatpak.ref": f"app/{pf.APP_IDS[frontend]}/{flatpak_arch}/master",
        "org.flatpak.timestamp": str(ts),
    }
    if commit:
        labels["org.flatpak.subject"] = f"Built from {commit}"
    return {"architecture": arch, "config": {"Labels": labels}}


def current(frontend, commit=REL, archs=("amd64", "arm64"), ts=1_790_000_000):
    images = []
    for arch in archs:
        image = pf.parse_ghcr_image(frontend, oci_config(frontend, arch, commit, ts))
        image.tags = [frontend if arch == "amd64" else f"{frontend}-aarch64"]
        images.append(image)
    return images


class FakeHistory:
    """Commits OLD -> REL -> HEAD on dev; FOREIGN is unknown here."""

    def __init__(self, changes=None, last_change=None):
        # (a, b) -> changed paths
        self.changes = changes or {}
        self.last_change = last_change

    def is_ancestor(self, a, b):
        order = [OLD, REL, HEAD]
        if BRANCH in (a, b):
            return a == b
        if a not in order or b not in order:
            return None
        return order.index(a) <= order.index(b)

    def changed(self, a, b):
        return self.changes.get((a, b), [])

    def last_change_time(self, frontend, sha):
        return self.last_change


def released(sha=REL, head=REL, run=None):
    return {
        "sha": sha,
        "tag_head": head,
        "latest_run": run or {"head_sha": sha, "status": "completed", "conclusion": "success"},
    }


def check(frontend, images, rel=None, history=None):
    return pf.evaluate(frontend, images, rel or released(), history or FakeHistory())


# ── parsing GHCR's OCI config ──────────────────────────────────────────────


def test_parse_reads_commit_ref_and_time_from_oci_config_labels():
    img = pf.parse_ghcr_image("kde", oci_config("kde"))
    assert img.commit == REL and img.app_id == "org.tunaos.InstallerKde"
    assert img.timestamp == 1_790_000_000 and img.tags == ["kde"]


def test_parse_tolerates_a_subject_without_a_sha():
    config = oci_config("kde", commit=None)
    config["config"]["Labels"]["org.flatpak.subject"] = "Export org.tunaos.InstallerKde"
    assert pf.parse_ghcr_image("kde", config).commit is None


def test_missing_registry_tag_returns_no_image(monkeypatch):
    def missing_manifest(request, timeout):
        assert request.full_url.endswith("/manifests/pantheon")
        raise urllib.error.HTTPError(request.full_url, 404, "Not Found", {}, None)

    monkeypatch.setattr(pf.urllib.request, "urlopen", missing_manifest)
    assert pf.load_ghcr_image("pantheon", "token") is None


def test_loads_both_architecture_tags(monkeypatch):
    requested = []
    monkeypatch.setattr(pf, "FRONTENDS", ("kde",))
    monkeypatch.setattr(pf, "load_ghcr_token", lambda: "token")
    monkeypatch.setattr(
        pf,
        "load_ghcr_image",
        lambda frontend, token, tag: requested.append((frontend, token, tag)),
    )

    assert pf.load_ghcr_images() == []
    assert requested == [
        ("kde", "token", "kde"),
        ("kde", "token", "kde-aarch64"),
    ]


# ── the release.yml path rule ─────────────────────────────────────────────


def test_touches_mirrors_release_yml():
    paths = ["frontends/kde/main.qml", "docs/x.md", "README.md", "AGENTS.md",
             "bootc_installer/main.py", "fisherman/fisherman/go.mod", "shared/recipe/x.json"]
    # Falsification: with the old rule a fisherman pin bump touched only gnome,
    # so release.yml skipped Publish (xfce) after tuna-os/fisherman#484 and the
    # live overlay kept the old XFCE bundle.
    assert pf.touches("kde", paths) == ["frontends/kde/main.qml", "fisherman/fisherman/go.mod"]
    assert pf.touches("gnome", paths) == ["bootc_installer/main.py", "fisherman/fisherman/go.mod", "shared/recipe/x.json"]
    assert pf.touches("niri", paths) == ["fisherman/fisherman/go.mod"]
    for frontend in ("kde", "cosmic", "niri", "xfce", "pantheon"):
        assert pf.touches(frontend, ["fisherman/fisherman/go.mod"]) == ["fisherman/fisherman/go.mod"]
        assert pf.touches(frontend, ["fisherman-notes.md", "fisherman/README.md"]) == []


def test_touches_ignores_files_no_flatpak_contains():
    # #567: a workflow edit marked gnome stale and regenerated screenshots
    # marked kde and niri stale, though neither changes a built Flatpak.
    assert pf.touches("gnome", [".github/workflows/publish-oci.yml"]) == []
    shots = ["frontends/kde/docs/screenshots/12-account.png", "frontends/kde/README.md"]
    assert pf.touches("kde", shots) == []
    assert pf.touches("kde", shots + ["frontends/kde/main.qml"]) == ["frontends/kde/main.qml"]


def test_touches_ignores_ci_and_budget_metadata():
    paths = [".ste-budget", ".tekton/cosmic.yaml", "frontends/kde/.ste-budget",
             "frontends/kde/src/window.qml"]
    assert pf.touches("gnome", paths) == []
    assert pf.touches("kde", paths) == ["frontends/kde/src/window.qml"]


# ── verdicts ──────────────────────────────────────────────────────────────


def test_exact_release_commit_is_fresh():
    v = check("cosmic", current("cosmic"))
    assert not v.stale and v.reasons == []


def test_older_build_with_no_frontend_change_since_is_fresh():
    # release.yml skips an unchanged frontend, so an older build is correct.
    hist = FakeHistory({(OLD, REL): ["frontends/kde/x.qml", "docs/a.md"]})
    assert not check("niri", current("niri", OLD), history=hist).stale


def test_older_build_with_unpublished_changes_is_stale():
    hist = FakeHistory({(OLD, REL): ["frontends/niri/src/main.rs"]})
    v = check("niri", current("niri", OLD), history=hist)
    assert v.stale and "frontends/niri/src/main.rs" in v.reasons[0]


def test_build_from_outside_prod_is_stale():
    v = check("kde", current("kde", FOREIGN))
    assert v.stale and "not in this repository" in v.reasons[0]
    v = check("kde", current("kde", BRANCH), released(head=HEAD))
    assert v.stale and "not in a release" in v.reasons[0]


def test_build_newer_than_the_last_release_is_fresh():
    # The release for HEAD is still publishing (or someone republished by
    # hand): the build already covers HEAD's changes.
    images = current("niri", HEAD)
    hist = FakeHistory({(REL, HEAD): ["frontends/niri/a.rs"]})
    failed = released(head=HEAD, run={"head_sha": HEAD, "status": "completed", "conclusion": "failure"})
    v = check("niri", images, failed, hist)
    assert not v.stale and v.reasons == [] and v.notes == []


def test_frontend_tag_and_wrong_app_are_checked():
    v = check("kde", current("kde"))
    assert not v.stale
    wrong = pf.parse_ghcr_image("kde", {
        "architecture": "amd64",
        "config": {"Labels": {
            "org.flatpak.ref": "app/org.example.Other/x86_64/master",
            "org.flatpak.subject": f"Built from {REL}",
        }},
    })
    v = check("kde", [wrong])
    assert v.stale and "expected app id" in v.reasons[0]


def test_no_successful_release_is_stale():
    v = check("gnome", current("gnome"), rel=released(sha=None))
    assert v.stale and "no successful release.yml" in v.reasons[0]


def test_timestamp_fallback_without_a_commit():
    images = current("kde", commit=None, ts=100)
    assert check("kde", images, history=FakeHistory(last_change=50)).stale is False
    v = check("kde", images, history=FakeHistory(last_change=200))
    assert v.stale and "time comparison" in v.reasons[0]


def test_unreleased_prod_changes():
    images = current("kde")
    hist = FakeHistory({(REL, HEAD): ["frontends/kde/a.qml"]})
    # Release for HEAD still running: noted, not failed.
    running = released(head=HEAD, run={"head_sha": HEAD, "status": "in_progress", "conclusion": None})
    v = check("kde", images, running, hist)
    assert not v.stale and "in_progress" in v.notes[0]
    # Release for HEAD failed: stale.
    failed = released(head=HEAD, run={"head_sha": HEAD, "status": "completed", "conclusion": "failure"})
    v = check("kde", images, failed, hist)
    assert v.stale and "`failure`" in v.reasons[0]
    # Nothing ever ran for HEAD: stale.
    never = released(head=HEAD, run={"head_sha": REL, "status": "completed", "conclusion": "success"})
    assert check("kde", images, never, hist).stale
    # HEAD changed only other frontends: fresh.
    assert not check("kde", images, failed, FakeHistory({(REL, HEAD): ["frontends/niri/a"]})).stale


def test_render_names_each_stale_frontend():
    verdicts = [check(fe, current("gnome") if fe == "gnome" else []) for fe in pf.FRONTENDS]
    md = pf.render(verdicts, released(), pf.REGISTRY_URL)
    assert "| gnome | fresh |" in md and "| kde | **stale** |" in md
    assert "**5 of 6 frontends stale**: kde, cosmic, niri, xfce, pantheon" in md


def test_missing_tag_is_stale():
    verdict = check("pantheon", [])
    assert verdict.stale and "`tuna-os/bootc-installer:pantheon`" in verdict.reasons[0]


def test_missing_aarch64_tag_is_stale():
    verdict = check("kde", current("kde", archs=("amd64",)))
    assert verdict.stale
    assert any("kde-aarch64" in reason and "no" in reason for reason in verdict.reasons)


def test_stale_aarch64_tag_makes_frontend_stale():
    images = current("kde")
    images[1].commit = OLD
    history = FakeHistory({(OLD, REL): ["frontends/kde/main.qml"]})
    verdict = check("kde", images, history=history)
    assert verdict.stale
    assert any("kde-aarch64" in reason and "never published" in reason for reason in verdict.reasons)


def test_frontend_tag_current_and_stale_subjects():
    current_verdict = check("gnome", current("gnome", REL))
    stale_verdict = check("gnome", current("gnome", OLD), history=FakeHistory({
        (OLD, REL): ["bootc_installer/main.py"],
    }))
    assert not current_verdict.stale
    assert stale_verdict.stale and "never published" in stale_verdict.reasons[0]


def test_only_nonshipping_changes_since_release_remain_current():
    history = FakeHistory({(REL, HEAD): [".ste-budget", ".tekton/e2e.yaml"]})
    run = {"head_sha": HEAD, "status": "completed", "conclusion": "failure"}
    assert not check("gnome", current("gnome"), released(head=HEAD, run=run), history).stale
