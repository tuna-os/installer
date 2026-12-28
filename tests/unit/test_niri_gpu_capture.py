"""How screenshots-niri-gpu.yml starts its container, and what a failed run leaves.

The tuna-iso-gpu runner is a pod with nested podman and no Docker daemon, so
the job cannot use a job-level `container:`; a step calls `podman run`. The
capture needs a GPU, so these tests hold only the parts that need none.
"""

import os
import re
import subprocess
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
WORKFLOW = REPO / ".github" / "workflows" / "screenshots-niri-gpu.yml"
GPU = REPO / "frontends" / "niri" / "tests" / "gpu"


def test_the_job_starts_its_container_with_podman():
    job = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))["jobs"]["capture"]
    assert job["runs-on"] == "tuna-iso-gpu"
    assert "container" not in job

    runs = [step["run"] for step in job["steps"] if "podman run" in step.get("run", "")]
    assert len(runs) == 1
    assert "--device /dev/dri/renderD128" in runs[0]
    assert "--privileged" not in runs[0]
    assert re.search(r"registry\.fedoraproject\.org/fedora:\d+@sha256:[0-9a-f]{64}", runs[0])
    assert "bash frontends/niri/tests/gpu/ci.sh" in runs[0]


def test_the_scripts_parse_and_are_executable():
    for name in ("ci.sh", "run.sh"):
        script = GPU / name
        assert os.access(script, os.X_OK), name
        subprocess.run(["bash", "-n", str(script)], check=True)


def test_a_failed_capture_keeps_and_prints_the_logs(tmp_path):
    daemon = tmp_path / "fishermand"
    daemon.write_text("#!/bin/sh\necho mock-daemon-says-no >&2\nexit 1\n", encoding="utf-8")
    daemon.chmod(0o755)
    out = tmp_path / "out"

    result = subprocess.run(
        [str(GPU / "run.sh"), str(daemon), str(out)],
        capture_output=True, text=True, timeout=60, check=False,
    )

    assert result.returncode != 0
    assert "mock-daemon-says-no" in (out / "fishermand.log").read_text(encoding="utf-8")
    assert "fishermand.log" in result.stdout
    assert "mock-daemon-says-no" in result.stdout


def _stub(path: Path, body: str) -> None:
    path.write_text("#!/bin/sh\n" + body, encoding="utf-8")
    path.chmod(0o755)


def _fake_session(tmp_path: Path, pick_works: bool) -> dict:
    """Stand-ins for the daemon, weston, niri, grim and wtype.

    The fake installer has six pages. Enter moves on, except on page 4 (Disk)
    until Tab then Space has picked a disk. grim writes the page it is on.
    """
    bin_dir = tmp_path / "bin"
    state = tmp_path / "state"
    bin_dir.mkdir()
    state.mkdir()
    (state / "page").write_text("1")
    sock = "import socket,sys,time;s=socket.socket(socket.AF_UNIX);s.bind(sys.argv[1]);time.sleep(60)"
    _stub(bin_dir / "fishermand", f'''
while [ $# -gt 0 ]; do [ "$1" = --socket-dir ] && dir=$2; shift; done
exec python3 -c '{sock}' "$dir/io.tunaos.Fisherman"
''')
    _stub(bin_dir / "weston", f'exec python3 -c \'{sock}\' "$XDG_RUNTIME_DIR/host-0"\n')
    _stub(bin_dir / "niri", f'''
cp "$2" "{state}/niri.kdl"
exec python3 -c '{sock}' "$XDG_RUNTIME_DIR/wayland-1"
''')
    _stub(bin_dir / "grim", f'''
echo "page $(cat "{state}/page") picked $(cat "{state}/picked" 2>/dev/null)" > "$1"
''')
    pick = "echo yes > picked" if pick_works else ":"
    _stub(bin_dir / "wtype", f'''
cd "{state}"
page=$(cat page)
case "$2" in
  Tab) touch focus ;;
  space) [ -e focus ] && {pick} ;;
  Return)
    if [ "$page" -eq 4 ] && [ ! -e picked ]; then exit 0; fi
    [ "$page" -lt 6 ] && echo $((page + 1)) > page ;;
esac
exit 0
''')
    env = dict(os.environ, PATH=f"{bin_dir}:{os.environ['PATH']}",
               UI_WAIT="0", SETTLE="0", PAGES="12", MIN_PAGES="6")
    return {"env": env, "state": state, "out": tmp_path / "out"}


def _capture(tmp_path: Path, pick_works: bool):
    fake = _fake_session(tmp_path, pick_works)
    # run.sh sleeps 2 s after each Enter; shadow sleep so the test is quick.
    _stub(tmp_path / "bin" / "sleep", "exit 0\n")
    result = subprocess.run(
        [str(GPU / "run.sh"), str(tmp_path / "bin" / "fishermand"), str(fake["out"])],
        capture_output=True, text=True, timeout=120, check=False, env=fake["env"],
    )
    return result, fake


def test_the_capture_picks_a_disk_and_stops_at_the_end_of_the_flow(tmp_path):
    result, fake = _capture(tmp_path, pick_works=True)

    assert result.returncode == 0, result.stdout + result.stderr
    shots = sorted(p.name for p in fake["out"].glob("page-*.png"))
    assert shots == [f"page-0{n}.png" for n in range(1, 8)]
    # Page 4 appears twice: before and after the disk was picked.
    assert (fake["out"] / "page-04.png").read_text().strip() == "page 4 picked"
    assert (fake["out"] / "page-05.png").read_text().strip() == "page 4 picked yes"
    assert (fake["out"] / "page-07.png").read_text().startswith("page 6")
    assert "skip-at-startup" in (fake["state"] / "niri.kdl").read_text()


def test_the_capture_fails_when_the_flow_stalls_early(tmp_path):
    result, fake = _capture(tmp_path, pick_works=False)

    assert result.returncode != 0
    assert "expected at least 6" in result.stdout
    shots = sorted(p.name for p in fake["out"].glob("page-*.png"))
    assert shots == ["page-01.png", "page-02.png", "page-03.png", "page-04.png"]
