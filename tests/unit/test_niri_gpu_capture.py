"""How screenshots-niri-gpu.yml starts its container, and what a failed run leaves.

The tuna-iso-gpu runner is a pod with nested podman and no Docker daemon, so
the job cannot use a job-level `container:`; a step calls `podman run`. The
capture needs a GPU, so these tests hold only the parts that need none.
"""

import json
import os
import re
import subprocess
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
WORKFLOW = REPO / ".github" / "workflows" / "screenshots-niri-gpu.yml"
GPU = REPO / "frontends" / "niri" / "tests" / "gpu"
UI = REPO / "frontends" / "niri" / "ui"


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


def _fake_session(
    tmp_path: Path,
    pick_works: bool = True,
    handoff_mode: str = "reboot",
    immediate_quit: bool = False,
    reap_children: bool = True,
    second_window: bool = True,
) -> dict:
    """Stand-ins for the daemon, weston, niri, quickshell, grim and wtype.

    Models the real installer.qml pages and keyboard focus rules:
    - Disk requires Tab + Space to pick a disk before Return advances.
    - Account requires filling username/password/confirm and moving focus off
      the DTextFields before Return advances; Tab + Space on a field types a
      space and later hits Back.
    - Installing runs asynchronously and settles on Recovery key.
    - Recovery key requires Tab x2 + Space to toggle recoveryAckButton.
    - Handoff in reboot mode requires Tab x2 + Space on Not now (Tab 1 is
      Restart); in migrate mode Return/Continue quits Quickshell.
    - Done is terminal; Tab + Space hits Close (Qt.quit()).
    """
    bin_dir = tmp_path / "bin"
    state = tmp_path / "state"
    bin_dir.mkdir()
    state.mkdir()
    (state / "page").write_text("welcome", encoding="utf-8")
    (state / "tab").write_text("0", encoding="utf-8")
    if immediate_quit:
        (state / "quickshell_quit").write_text("", encoding="utf-8")
    sock = (
        "import socket,sys,time;"
        "s=socket.socket(socket.AF_UNIX);s.bind(sys.argv[1]);time.sleep(60)"
    )
    _stub(
        bin_dir / "fishermand",
        f'''
while [ $# -gt 0 ]; do [ "$1" = --socket-dir ] && dir=$2; shift; done
exec python3 -c '{sock}' "$dir/io.tunaos.Fisherman"
''',
    )
    _stub(bin_dir / "weston", f'exec python3 -c \'{sock}\' "$XDG_RUNTIME_DIR/host-0"\n')
    # The second Quickshell (no accessibility variable) marks that its window
    # is on screen, unless the test says that it opens none.
    window = ":" if not second_window else f'touch "{state / "second_window"}"'
    _stub(
        bin_dir / "quickshell",
        f'''[ -n "$QT_LINUX_ACCESSIBILITY_ALWAYS_ON" ] || {window}
exec python3 -c '
import os, sys, time
while not os.path.exists(sys.argv[1]):
    time.sleep(0.005)
' "{state / "quickshell_quit"}"
''',
    )
    if reap_children:
        niri_launch = '[ -n "$cmd" ] && "$cmd" &\n'
        niri_wait = (
            "end = time.monotonic() + 60\n"
            "while time.monotonic() < end:\n"
            "    try:\n"
            "        while os.waitpid(-1, os.WNOHANG)[0]:\n"
            "            pass\n"
            "    except ChildProcessError:\n"
            "        pass\n"
            "    time.sleep(0.01)\n"
        )
    else:
        niri_launch = ""
        niri_wait = (
            "if sys.argv[2]:\n"
            "    subprocess.Popen([sys.argv[2]])\n"
            "time.sleep(60)\n"
        )
    _stub(
        bin_dir / "niri",
        f'''
cp "$2" "{state}/niri.kdl"
cmd=$(sed -n 's/^spawn-at-startup "\\(.*\\)"/\\1/p' "$2")
{niri_launch}exec python3 -c '
import os, socket, subprocess, sys, time
s = socket.socket(socket.AF_UNIX)
s.bind(sys.argv[1])
{niri_wait}' "$XDG_RUNTIME_DIR/wayland-1" "$cmd"
''',
    )
    _stub(
        bin_dir / "grim",
        f'''
cd "{state}"
if [ -e quickshell_quit ]; then
  echo "BLANK COMPOSITOR FRAME" > "$1"
  exit 0
fi
if [ -e second_window ]; then
  echo "second window" > "$1"
  exit 0
fi
page=$(cat page)
case "$page" in
  disk) echo "page disk picked $(cat picked 2>/dev/null)" > "$1" ;;
  account)
    u=$(cat user 2>/dev/null || true)
    f=$(cat fullname 2>/dev/null || true)
    p=$(cat pass 2>/dev/null || true)
    c=$(cat confirm 2>/dev/null || true)
    s=$([ -e show_pw ] && echo yes || echo no)
    echo "page account user=$u fullname=$f pass=$p confirm=$c show=$s" > "$1"
    ;;
  installing)
    polls=$(cat install_polls 2>/dev/null || echo 0)
    polls=$((polls + 1))
    echo "$polls" > install_polls
    echo "page installing step $polls" > "$1"
    if [ "$polls" -ge 2 ]; then
      echo recovery > page
      echo 0 > tab
    fi
    ;;
  recovery)
    echo "page recovery ack=$([ -e recovery_ack ] && echo yes || echo no)" > "$1"
    ;;
  handoff)
    echo "page handoff mode={handoff_mode}" > "$1"
    ;;
  *)
    echo "page $page" > "$1"
    ;;
esac
''',
    )
    pick = "echo yes > picked" if pick_works else ":"
    _stub(
        bin_dir / "wtype",
        f'''
cd "{state}"
page=$(cat page)
tab=$(cat tab 2>/dev/null || echo 0)

set_page() {{
  echo "$1" > page
  echo 0 > tab
}}

quit_qs() {{
  touch quickshell_quit
  python3 -c 'import time; time.sleep(0.03)'
}}

if [ "$1" = "-k" ]; then
  case "$2" in
    Tab)
      tab=$((tab + 1))
      echo "$tab" > tab
      ;;
    space)
      case "$page" in
        disk)
          [ "$tab" -eq 1 ] && {pick}
          ;;
        account)
          case "$tab" in
            1) printf ' ' >> user ;;
            2) printf ' ' >> fullname ;;
            3) printf ' ' >> pass ;;
            4) printf ' ' >> confirm ;;
            5) touch show_pw ;;
            6) echo "account_back_clicked" >> bad_actions; set_page encryption ;;
          esac
          ;;
        recovery)
          [ "$tab" -eq 2 ] && touch recovery_ack
          ;;
        handoff)
          if [ "{handoff_mode}" = "migrate" ]; then
            [ "$tab" -ge 1 ] && quit_qs
          else
            [ "$tab" -eq 1 ] && echo "restart_clicked" >> bad_actions
            [ "$tab" -eq 2 ] && set_page done
          fi
          ;;
        done)
          [ "$tab" -eq 1 ] && quit_qs
          [ "$tab" -eq 2 ] && echo "poweroff_clicked" >> bad_actions
          [ "$tab" -eq 3 ] && echo "restart_clicked" >> bad_actions
          ;;
      esac
      ;;
    Return)
      case "$page" in
        welcome) set_page session ;;
        session) set_page source ;;
        source) set_page disk ;;
        disk) [ -e picked ] && set_page encryption ;;
        encryption) set_page account ;;
        account)
          if [ "$tab" -ge 1 ] && [ "$tab" -le 4 ]; then exit 0; fi
          u=$(cat user 2>/dev/null || true)
          p=$(cat pass 2>/dev/null || true)
          c=$(cat confirm 2>/dev/null || true)
          [ -n "$u" ] && [ -n "$p" ] && [ "$p" = "$c" ] && set_page confirm
          ;;
        confirm) set_page installing ;;
        recovery) [ -e recovery_ack ] && set_page handoff ;;
        handoff) [ "{handoff_mode}" = "migrate" ] && quit_qs ;;
      esac
      ;;
  esac
else
  if [ "$page" = "account" ]; then
    case "$tab" in
      1) printf '%s' "$1" >> user ;;
      2) printf '%s' "$1" >> fullname ;;
      3) printf '%s' "$1" >> pass ;;
      4) printf '%s' "$1" >> confirm ;;
    esac
  fi
fi
exit 0
''',
    )
    env = dict(
        os.environ,
        PATH=f"{bin_dir}:{os.environ['PATH']}",
        UI_WAIT="0",
        SETTLE="0",
        INSTALL_WAIT="5",
        PAGES="24",
        MIN_PAGES="9",
    )
    return {"env": env, "state": state, "out": tmp_path / "out"}


def _capture(
    tmp_path: Path,
    pick_works: bool = True,
    handoff_mode: str = "reboot",
    immediate_quit: bool = False,
    reap_children: bool = True,
    second_window: bool = True,
):
    fake = _fake_session(
        tmp_path,
        pick_works=pick_works,
        handoff_mode=handoff_mode,
        immediate_quit=immediate_quit,
        reap_children=reap_children,
        second_window=second_window,
    )
    # run.sh sleeps between steps; shadow sleep so the test is quick.
    _stub(tmp_path / "bin" / "sleep", "exit 0\n")
    result = subprocess.run(
        [str(GPU / "run.sh"), str(tmp_path / "bin" / "fishermand"), str(fake["out"])],
        capture_output=True, text=True, timeout=120, check=False, env=fake["env"],
    )
    return result, fake


def test_the_capture_walks_the_full_happy_flow_and_stops_on_done(tmp_path):
    result, fake = _capture(tmp_path, pick_works=True, handoff_mode="reboot")

    assert result.returncode == 0, result.stdout + result.stderr
    shots = sorted(fake["out"].glob("page-*.png"))
    contents = [p.read_text(encoding="utf-8").strip() for p in shots]
    assert len(shots) == 14, contents
    assert contents[0] == "page welcome"
    assert contents[3] == "page disk picked"
    assert contents[4] == "page disk picked yes"
    assert contents[5] == "page encryption"
    assert contents[6] == "page account user= fullname= pass= confirm= show=no"
    assert contents[7] == (
        "page account user=tuna fullname=Tuna pass=tunapass1 confirm=tunapass1 show=no"
    )
    assert contents[8] == "page confirm"
    assert contents[9].startswith("page installing")
    assert contents[10] == "page recovery ack=no"
    assert contents[11] == "page recovery ack=yes"
    assert contents[12] == "page handoff mode=reboot"
    assert contents[13] == "page done"
    assert not (fake["state"] / "quickshell_quit").exists()
    assert not (fake["state"] / "bad_actions").exists()
    assert all("BLANK COMPOSITOR FRAME" not in c for c in contents)
    assert "skip-at-startup" in (fake["state"] / "niri.kdl").read_text(encoding="utf-8")
    # One AT-SPI dump per capture and one without the variable. The stubs have
    # no accessibility bus, which is reported and does not fail the capture.
    dumps = sorted(p.name for p in (fake["out"] / "atspi").glob("*.json"))
    assert dumps == ["no-env-page-01.json"] + [f"page-{n:02d}.json" for n in range(1, 15)]
    report = (fake["out"] / "atspi-report.md").read_text(encoding="utf-8")
    assert report.strip() in result.stdout


def test_a_second_quickshell_without_a_window_is_not_dumped(tmp_path):
    result, fake = _capture(tmp_path, second_window=False)

    assert result.returncode == 0, result.stdout + result.stderr
    record = json.loads((fake["out"] / "atspi" / "no-env-page-01.json").read_text())
    assert record == {"status": "failed", "error": "the second Quickshell showed no window"}


def test_the_capture_stops_cleanly_without_blank_frame_on_migrate_exit(tmp_path):
    result, fake = _capture(tmp_path, pick_works=True, handoff_mode="migrate")

    assert result.returncode == 0, result.stdout + result.stderr
    shots = sorted(fake["out"].glob("page-*.png"))
    contents = [p.read_text(encoding="utf-8").strip() for p in shots]
    assert contents[-1] == "page handoff mode=migrate", contents
    assert all("BLANK COMPOSITOR FRAME" not in c for c in contents)


def test_the_capture_fails_when_the_flow_stalls_early(tmp_path):
    result, fake = _capture(tmp_path, pick_works=False)

    assert result.returncode != 0
    shots = sorted(p.name for p in fake["out"].glob("page-*.png"))
    assert shots == ["page-01.png", "page-02.png", "page-03.png", "page-04.png"]


def test_the_capture_fails_without_blank_frame_when_quickshell_exits_early(tmp_path):
    result, fake = _capture(tmp_path, immediate_quit=True)

    assert result.returncode != 0
    shots = sorted(fake["out"].glob("page-*.png"))
    assert shots == []


def test_the_capture_stops_cleanly_when_exited_quickshell_is_an_unreaped_zombie(tmp_path):
    result, fake = _capture(
        tmp_path,
        pick_works=True,
        handoff_mode="migrate",
        reap_children=False,
    )

    assert result.returncode == 0, result.stdout + result.stderr
    shots = sorted(fake["out"].glob("page-*.png"))
    contents = [p.read_text(encoding="utf-8").strip() for p in shots]
    assert contents[-1] == "page handoff mode=migrate", contents
    assert all("BLANK COMPOSITOR FRAME" not in c for c in contents)


def test_ci_installs_symbol_fonts_for_ui_glyphs():
    ci = (GPU / "ci.sh").read_text(encoding="utf-8")
    for pkg in (
        "dejavu-sans-fonts",
        "google-noto-sans-symbols-fonts",
        "google-noto-sans-symbols-2-fonts",
    ):
        assert pkg in ci, f"missing font package {pkg} in ci.sh"


def test_dlistitem_focus_ring_stays_inside_clipped_list_bounds():
    text = (UI / "DListItem.qml").read_text(encoding="utf-8")
    assert "-Theme.focusRingOffset" not in text
    assert "border.color: root.isSelected ? Theme.selectionMark : Theme.primary" in text
    assert "topLeftRadius: parent.topLeftRadius" in text
    assert "bottomLeftRadius: parent.bottomLeftRadius" in text


def test_ci_runs_the_capture_with_what_the_atspi_dump_needs():
    ci = (GPU / "ci.sh").read_text(encoding="utf-8")
    for pkg in ("at-spi2-core", "dbus-daemon", "python3-pyatspi"):
        assert pkg in ci, f"missing package {pkg} in ci.sh"
    assert "dbus-run-session -- frontends/niri/tests/gpu/run.sh" in ci


def test_ci_checks_the_atspi_dump_imports_before_it_builds():
    ci = (GPU / "ci.sh").read_text(encoding="utf-8")
    # pyatspi needs DBus-1.0.typelib, which python3-pyatspi does not pull in.
    assert re.search(r"(?<![\w-])gobject-introspection(?![\w-])", ci)
    preflight = ci.index("python3 -I -c 'import pyatspi'")
    assert ci.rindex("dnf -y install") < preflight < ci.index("go build")
