"""Headless contract tests for FishermanSession — no GTK; a real subprocess
only where the test says so."""
import io
import json
import os
import pathlib
import shutil
import signal
import subprocess
import tempfile
import unittest
from unittest.mock import MagicMock, patch

from bootc_installer.utils import fisherman_session
from bootc_installer.utils.fisherman_session import FishermanSession


def _fake_popen(pid=4242, poll_sequence=(None, None, 0)):
    """Build a MagicMock standing in for subprocess.Popen's return value.

    poll_sequence is consumed one call at a time, then repeats the last value.
    """
    proc = MagicMock()
    proc.pid = pid
    seq = list(poll_sequence)

    def _poll():
        if seq:
            value = seq.pop(0)
        else:
            value = poll_sequence[-1]
        return value

    proc.poll.side_effect = _poll
    return proc


# The recipe the session hands to fisherman on stdin; never a file.
_RECIPE = {"disk": "/dev/vda", "hostname": "h",
           "encryption": {"type": "luks-passphrase", "passphrase": "s3cret"}}


class FishermanSessionLaunchTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)
        self.cache_dir = os.path.join(self.tmp, "cache")
        self.log_path = os.path.join(self.cache_dir, "install.log")

    def _session(self, popen=None, in_flatpak=False):
        return FishermanSession(
            _RECIPE,
            in_flatpak=in_flatpak,
            stage_base=self.tmp,
            cache_dir=self.cache_dir,
            host_path=os.path.join(self.cache_dir, "fisherman"),
            log_path=self.log_path,
            popen=popen or (lambda argv, **kw: _fake_popen()),
        )

    def test_launch_creates_the_log_dir_and_starts_process(self):
        popen = MagicMock(side_effect=lambda argv, **kw: _fake_popen())
        session = self._session(popen=popen)
        argv = session.launch()
        self.assertIsNotNone(argv)
        self.assertTrue(os.path.isdir(os.path.dirname(self.log_path)))
        popen.assert_called_once()
        self.assertIsNotNone(session.proc)

    def test_launch_removes_only_the_log_of_an_old_version(self):
        """An old version wrote fisherman-output.log in the cache, and it
        can hold a recovery key. install.log stays."""
        os.makedirs(self.cache_dir)
        legacy = os.path.join(self.cache_dir, "fisherman-output.log")
        for path in (legacy, self.log_path):
            with open(path, "w") as f:
                f.write("from a previous run\n")
        self._session().launch()
        self.assertFalse(os.path.exists(legacy))
        with open(self.log_path) as f:
            self.assertTrue(f.read().startswith("from a previous run\n"))

    def test_launch_returns_none_when_staging_fails(self):
        # in_flatpak=True + a stage_base that fails the private-path check
        # (world-writable) makes stage_on_host() refuse.
        os.chmod(self.tmp, 0o777)
        session = self._session(in_flatpak=True)
        self.addCleanup(os.chmod, self.tmp, 0o700)
        argv = session.launch()
        self.assertIsNone(argv)
        self.assertIsNone(session.proc)


class FishermanSessionLogModeTests(unittest.TestCase):
    """bash's `>` used to create the log, so its mode followed the umask:
    0644 under 022, world-readable. The session creates it 0600 itself."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)
        self.cache_dir = os.path.join(self.tmp, "cache")
        self.log_path = os.path.join(self.cache_dir, "install.log")
        old = os.umask(0o022)
        self.addCleanup(os.umask, old)

    def _launch(self):
        session = FishermanSession(
            _RECIPE,
            in_flatpak=False,
            stage_base=self.tmp,
            cache_dir=self.cache_dir,
            host_path=os.path.join(self.cache_dir, "fisherman"),
            log_path=self.log_path,
            popen=lambda argv, **kw: _fake_popen(),
        )
        return session.launch()

    def _mode(self):
        return os.stat(self.log_path).st_mode & 0o777

    def test_log_is_created_0600_before_the_process_starts(self):
        self._launch()
        self.assertEqual(self._mode(), 0o600)

    def test_the_wrapper_does_not_redirect_to_the_log(self):
        # #429: the wrapper's `>LOG` put fisherman's raw output, the key
        # included, on disk. The output now comes back on the pipe.
        argv = self._launch()
        self.assertNotIn(">", argv[-1])
        self.assertNotIn(self.log_path, " ".join(argv))

    def test_the_log_directory_is_created_0700(self):
        self._launch()
        self.assertEqual(os.stat(os.path.dirname(self.log_path)).st_mode & 0o777, 0o700)

    def test_a_world_readable_log_is_tightened_and_kept(self):
        os.makedirs(self.cache_dir, exist_ok=True)
        with open(self.log_path, "w") as f:
            f.write("earlier run\n")
        os.chmod(self.log_path, 0o644)
        self._launch()
        self.assertEqual(self._mode(), 0o600)
        with open(self.log_path) as f:
            self.assertTrue(f.read().startswith("earlier run\n"))

    def test_symlink_at_log_path_is_not_followed(self):
        os.makedirs(self.cache_dir, exist_ok=True)
        target = os.path.join(self.tmp, "elsewhere")
        with open(target, "w") as f:
            f.write("keep\n")
        os.symlink(target, self.log_path)
        self._launch()
        with open(target) as f:
            self.assertEqual(f.read(), "keep\n")


class FishermanSessionPollTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)

    def _launched_session(self, poll_sequence=(None, None, 0)):
        def popen(argv, **kw):
            return _fake_popen(poll_sequence=poll_sequence)

        session = FishermanSession(
            _RECIPE,
            in_flatpak=False,
            stage_base=self.tmp,
            cache_dir=self.tmp,
            host_path=os.path.join(self.tmp, "fisherman"),
            log_path=os.path.join(self.tmp, "install.log"),
            popen=popen,
        )
        session.launch()
        return session

    def test_poll_process_returns_none_before_exit(self):
        session = self._launched_session(poll_sequence=(None,))
        self.assertIsNone(session.poll_process())

    def test_poll_process_returns_exit_code(self):
        session = self._launched_session(poll_sequence=(0,))
        self.assertEqual(session.poll_process(), 0)

    def test_poll_process_without_launch_is_none(self):
        session = FishermanSession(_RECIPE)
        self.assertIsNone(session.poll_process())


def _piped_popen(output: bytes, poll_sequence=(0,)):
    """A Popen stand-in whose stdout is `output`, then EOF."""
    def popen(argv, **kw):
        proc = _fake_popen(poll_sequence=poll_sequence)
        proc.stdout = io.BytesIO(output)
        return proc
    return popen


class FishermanSessionOutputTests(unittest.TestCase):
    """fisherman's output comes back over the stdout pipe (#429); the session
    hands each line to the caller and writes it to the log."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)
        self.log_path = os.path.join(self.tmp, "install.log")

    def _session(self, popen):
        return FishermanSession(
            _RECIPE, in_flatpak=False, stage_base=self.tmp, cache_dir=self.tmp,
            host_path=os.path.join(self.tmp, "fisherman"), log_path=self.log_path,
            popen=popen)

    def test_the_output_is_read_from_a_stdout_pipe_with_stderr_joined(self):
        popen = MagicMock(side_effect=lambda argv, **kw: _fake_popen())
        self._session(popen).launch()
        self.assertIs(popen.call_args.kwargs.get("stdout"), subprocess.PIPE)
        self.assertIs(popen.call_args.kwargs.get("stderr"), subprocess.STDOUT)

    def test_open_log_for_tailing_is_true_once_launched(self):
        session = self._session(_piped_popen(b""))
        self.assertFalse(session.open_log_for_tailing())
        session.launch()
        self.assertTrue(session.open_log_for_tailing())
        self.assertTrue(session.open_log_for_tailing())

    def test_lines_arrive_in_order_without_their_newline(self):
        session = self._session(_piped_popen(b"line one\nline two\n"))
        session.launch()
        session._reader.join(timeout=5)
        self.assertEqual(session.read_new_lines(), ["line one", "line two"])
        self.assertEqual(session.read_new_lines(), [])

    def test_read_new_lines_without_launch_is_empty(self):
        self.assertEqual(self._session(_piped_popen(b"")).read_new_lines(), [])

    def test_drain_remaining_returns_the_final_unterminated_line(self):
        session = self._session(_piped_popen(b"first\n\nfinal no newline"))
        session.launch()
        self.assertEqual(session.drain_remaining(), ["first", "final no newline"])
        # Nothing left: a second drain returns nothing rather than erroring.
        self.assertEqual(session.drain_remaining(), [])

    def test_drain_remaining_without_launch_is_empty(self):
        self.assertEqual(self._session(_piped_popen(b"")).drain_remaining(), [])

    def test_the_log_holds_every_line(self):
        session = self._session(_piped_popen(b"a\nb\n"))
        session.launch()
        session.drain_remaining()
        with open(self.log_path) as f:
            header, _, output = f.read().partition("\n")
        self.assertRegex(header, r"^=== install started.* ===$")
        self.assertEqual(output, "a\nb\n")


_PROGRESS = pathlib.Path(__file__).resolve().parents[2] / "shared" / "progress"
_KEY_SPEC = json.loads((_PROGRESS / "recovery-key-cases.json").read_text(encoding="utf-8"))
_TRANSCRIPT = _PROGRESS / _KEY_SPEC["transcript"]


class InstallLogRunsTests(unittest.TestCase):
    """shared/progress/README.md, "Install log" (#457): one file that keeps
    every run, and code that reads or changes only the last one."""

    HEADER = r"^=== install started.* ===$"

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.log_path = os.path.join(self.tmp, "state", "install.log")

    def _run(self, output, log_path=None, **kw):
        session = FishermanSession(
            _RECIPE, in_flatpak=False, stage_base=self.tmp, cache_dir=self.tmp,
            host_path=os.path.join(self.tmp, "fisherman"),
            log_path=log_path or self.log_path, popen=_piped_popen(output), **kw)
        self.assertIsNotNone(session.launch())
        self.lines = session.drain_remaining()
        return session

    def _bytes(self):
        with open(self.log_path, "rb") as f:
            return f.read()

    def _write(self, data):
        os.makedirs(os.path.dirname(self.log_path), exist_ok=True)
        with open(self.log_path, "wb") as f:
            f.write(data)

    def _headers(self):
        return [line for line in self._bytes().decode().splitlines()
                if line.startswith("=== install started")]

    def test_two_runs_keep_the_first_and_have_two_headers(self):
        self._run(b"first\n")
        first = self._bytes()
        self._run(b"second\n")
        self.assertTrue(self._bytes().startswith(first))
        self.assertEqual(len(self._headers()), 2)
        for header in self._headers():
            self.assertRegex(header, self.HEADER)
        self.assertTrue(self._bytes().endswith(b" ===\nsecond\n"))

    def test_the_header_is_on_disk_before_fisherman_starts(self):
        seen = []

        def popen(argv, **kw):
            seen.append(self._headers())
            return _fake_popen()
        FishermanSession(_RECIPE, in_flatpak=False, stage_base=self.tmp, cache_dir=self.tmp,
                         log_path=self.log_path, popen=popen).launch()
        self.assertEqual(len(seen[0]), 1)

    def test_the_header_starts_on_a_new_line_after_a_torn_run(self):
        self._write(b"=== install started ===\ncut off by a power lo")
        self._run(b"second\n")
        self.assertEqual(len(self._headers()), 2)
        self.assertIn(b"power lo\n=== install started", self._bytes())

    def test_the_header_holds_no_recipe_content(self):
        self._run(b"")
        for value in ("/dev/vda", "s3cret"):
            self.assertNotIn(value, self._headers()[0])

    def test_a_log_that_cannot_be_opened_does_not_stop_the_install(self):
        blocker = os.path.join(self.tmp, "file")
        open(blocker, "w").close()
        for path in (os.path.join(blocker, "install.log"),  # no directory
                     self.tmp):                             # not a file
            with self.subTest(path=path), self.assertLogs("Installer::FishermanSession", "ERROR"):
                self._run(b"step\n", log_path=path)
                self.assertEqual(self.lines, ["step"])

    @unittest.skipUnless(os.path.exists("/dev/full"), "needs /dev/full")
    def test_a_log_that_cannot_be_written_does_not_stop_the_install(self):
        """A full disk: the header is the first write that fails."""
        real_open = os.open

        def full(path, flags, *a, **kw):
            return real_open("/dev/full" if path == self.log_path else path, flags, *a, **kw)
        with patch.object(fisherman_session.os, "open", side_effect=full), \
             patch.object(fisherman_session.os, "fchmod"), \
             self.assertLogs("Installer::FishermanSession", "ERROR"):
            self._run(b"step\n")
        self.assertEqual(self.lines, ["step"])

    def test_current_run_starts_at_the_last_header(self):
        current_run = fisherman_session.current_run
        old, new = "=== install started: a ===\nfatal: old\n", "=== install started: b ===\nnew\n"
        self.assertEqual(current_run(old + new), new)
        self.assertEqual(current_run("before\n" + new), new)
        self.assertEqual(current_run("no header\n"), "no header\n")
        self.assertEqual(current_run(""), "")
        # The words inside a line are not a header.
        self.assertEqual(current_run(new + "saw === install started\n"),
                         new + "saw === install started\n")

    def test_read_current_run_leaves_out_earlier_runs(self):
        self._run(b"fatal: old\n")
        self._run(b"new\n")
        text = fisherman_session.read_current_run(self.log_path)
        self.assertNotIn("fatal: old", text)
        self.assertTrue(text.endswith("new\n"))
        self.assertIsNone(fisherman_session.read_current_run(self.log_path + ".absent"))

    def test_read_current_run_redacts_repeated_recovery_key_in_current_run(self):
        key = _KEY_SPEC["key"]
        self._write((
            "=== install started: a ===\n"
            '{"type":"recovery_key","key":"old-key-9999"}\n'
            "=== install started: b ===\n"
            f"before: {key}\n"
            f'{{"type":"recovery_key","key":"{key}"}}\n'
            f'{{"type":"telemetry","detail":"{key}"}}\n'
        ).encode("utf-8"))
        text = fisherman_session.read_current_run(self.log_path)
        self.assertNotIn(key, text)
        self.assertNotIn("old-key-9999", text)
        self.assertIn("before: [redacted]", text)
        self.assertIn('{"type":"recovery_key","key":"[redacted]"}', text)
        self.assertIn('{"type":"telemetry","detail":"[redacted]"}', text)

    def test_a_run_with_no_log_does_not_show_or_scrub_the_run_before(self):
        """The last section of the file is then an earlier run's."""
        key = _KEY_SPEC["key"]
        self._run(b"fatal: old " + key.encode() + b"\n")
        before = self._bytes()
        with patch.object(fisherman_session.os, "makedirs", side_effect=PermissionError("no")):
            session = self._run(b"new\n")
        self.assertIsNone(fisherman_session.read_current_run(self.log_path))
        self.assertTrue(session.scrub_log(key))
        self.assertEqual(self._bytes(), before)
        # The next run has a log again.
        self._run(b"third\n")
        self.assertTrue(fisherman_session.read_current_run(self.log_path).endswith("third\n"))

    def test_a_run_that_cannot_be_staged_does_not_show_the_run_before(self):
        self._run(b"fatal: old\n")
        session = FishermanSession(_RECIPE, cache_dir=self.tmp, log_path=self.log_path)
        with patch.object(session, "stage", return_value=False):
            self.assertIsNone(session.launch())
        self.assertIsNone(fisherman_session.read_current_run(self.log_path))

    # A run of an old version: the key, and a byte that is not UTF-8.
    EARLIER = b"=== install started ===\nRecovery key: " + b"old-key \xff\r\n"

    def _two_runs(self):
        key = _KEY_SPEC["key"]
        self._write(self.EARLIER + b"=== install started ===\nkey is " + key.encode()
                    + b" \xfe\nlast\n")
        return key

    def test_the_scrub_changes_only_the_current_run(self):
        key = self._two_runs()
        self.assertTrue(fisherman_session.scrub_current_run(self.log_path, key))
        self.assertEqual(self._bytes(), self.EARLIER
                         + b"=== install started ===\nkey is [redacted] \xfe\nlast\n")

    def test_a_scrub_that_fails_keeps_the_log(self):
        key = self._two_runs()
        before = self._bytes()
        real_open = os.open

        def refuse(path, flags, *a, **kw):
            if path == self.log_path and flags & (os.O_RDWR | os.O_WRONLY):
                raise PermissionError("read-only")
            return real_open(path, flags, *a, **kw)
        with patch.object(fisherman_session.os, "open", side_effect=refuse), \
             self.assertLogs("Installer::FishermanSession", "ERROR"):
            self.assertFalse(fisherman_session.scrub_current_run(self.log_path, key))
        self.assertEqual(self._bytes(), before)

    def test_the_scrub_of_a_missing_log_is_not_an_error(self):
        self.assertTrue(fisherman_session.scrub_current_run(self.log_path, "key"))


class RecoveryKeyNeverReachesTheLogTests(unittest.TestCase):
    """#429: the log used to be fisherman's transport, so the key was on disk
    until scrub_log() ran. shared/progress/README.md ("Recovery key in a
    log"): a frontend must not write the key to a log file."""

    KEY = _KEY_SPEC["key"]

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)
        self.log_path = os.path.join(self.tmp, "install.log")

    def _session(self, popen=None):
        return FishermanSession(
            _RECIPE, in_flatpak=False, stage_base=self.tmp, cache_dir=self.tmp,
            host_path=os.path.join(self.tmp, "fisherman"), log_path=self.log_path,
            popen=popen)

    def _log(self):
        with open(self.log_path, encoding="utf-8") as f:
            return f.read()

    def test_the_transcript_reaches_the_page_whole_and_the_log_redacted(self):
        session = self._session(_piped_popen(_TRANSCRIPT.read_bytes()))
        session.launch()
        lines = session.drain_remaining()
        self.assertEqual(lines, _TRANSCRIPT.read_text(encoding="utf-8").splitlines())
        self.assertNotIn(self.KEY, self._log())
        self.assertIn(_KEY_SPEC["redacted_event"], self._log())

    def test_a_later_line_that_repeats_the_key_loses_it_too(self):
        out = _TRANSCRIPT.read_bytes() + f"stderr: unlocked with {self.KEY}\n".encode()
        session = self._session(_piped_popen(out))
        session.launch()
        session.drain_remaining()
        self.assertNotIn(self.KEY, self._log())

    def test_the_key_is_not_on_disk_while_the_install_still_runs(self):
        # A real wrapper that prints the transcript and keeps running: the
        # moment the old design left the key on disk, before any scrub.
        argv = ["bash", "-c", f'cat "{_TRANSCRIPT}"; exec sleep 30']
        with patch("bootc_installer.utils.fisherman_runner.build_argv", return_value=argv):
            session = self._session()
            session.launch()
        self.addCleanup(session.terminate)
        seen = []
        deadline = __import__("time").monotonic() + 10
        while not any('"recovery_key"' in line for line in seen):
            self.assertLess(__import__("time").monotonic(), deadline, seen)
            seen += session.read_new_lines()
            __import__("time").sleep(0.01)
        self.assertIsNone(session.poll_process())
        self.assertIn(self.KEY, "\n".join(seen))
        self.assertIn(_KEY_SPEC["redacted_event"], self._log())
        self.assertNotIn(self.KEY, self._log())


class FishermanSessionTerminateAndCleanupTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)
        # Never the real log or cache of the person who runs the tests.
        self.paths = {"cache_dir": self.tmp,
                      "log_path": os.path.join(self.tmp, "install.log")}

    def test_terminate_without_launch_is_a_noop(self):
        session = FishermanSession(_RECIPE)
        session.terminate()  # must not raise

    def test_terminate_skips_already_exited_process(self):
        session = FishermanSession(
            _RECIPE,
            **self.paths,
            popen=lambda argv, **kw: _fake_popen(poll_sequence=(0,)),
        )
        session.launch()
        with patch("os.killpg") as killpg:
            session.terminate()
            killpg.assert_not_called()

    def test_launch_starts_the_wrapper_in_its_own_session(self):
        popen = MagicMock(side_effect=lambda argv, **kw: _fake_popen())
        session = FishermanSession(_RECIPE, popen=popen, **self.paths)
        session.launch()
        self.assertIs(popen.call_args.kwargs.get("start_new_session"), True)

    def test_terminate_signals_the_wrappers_group_not_ours(self):
        session = FishermanSession(
            _RECIPE,
            **self.paths,
            popen=lambda argv, **kw: _fake_popen(pid=4242, poll_sequence=(None,)),
        )
        session.launch()
        with patch("os.killpg") as killpg, patch("os.getpgid", return_value=os.getpgrp()):
            session.terminate()
        killpg.assert_called_once_with(4242, signal.SIGTERM)
        self.assertNotEqual(killpg.call_args.args[0], os.getpgrp())
        session.proc.wait.assert_called_once_with(timeout=FishermanSession.TERMINATE_TIMEOUT)

    def test_terminate_falls_back_to_proc_terminate_if_killpg_fails(self):
        session = FishermanSession(
            _RECIPE,
            **self.paths,
            popen=lambda argv, **kw: _fake_popen(poll_sequence=(None,)),
        )
        session.launch()
        with patch("os.killpg", side_effect=OSError()):
            session.terminate()
            session.proc.terminate.assert_called_once()
        session.proc.wait.assert_called_once()

    def test_terminate_tolerates_a_wrapper_that_outlives_the_wait(self):
        session = FishermanSession(
            _RECIPE,
            **self.paths,
            popen=lambda argv, **kw: _fake_popen(poll_sequence=(None,)),
        )
        session.launch()
        session.proc.wait.side_effect = subprocess.TimeoutExpired("bash", 5)
        with patch("os.killpg"):
            session.terminate()  # must not raise

    def test_terminate_with_a_real_child_does_not_signal_the_installer(self):
        # A real wrapper through the real subprocess.Popen. The installer
        # (this test process) traps SIGTERM: before start_new_session the
        # wrapper shared our group and killpg delivered SIGTERM here too.
        received = []
        previous = signal.signal(signal.SIGTERM, lambda *a: received.append(a[0]))
        self.addCleanup(signal.signal, signal.SIGTERM, previous)
        with patch(
            "bootc_installer.utils.fisherman_runner.build_argv",
            return_value=["sleep", "30"],
        ):
            session = FishermanSession(
                _RECIPE,
                in_flatpak=False,
                cache_dir=os.path.join(self.tmp, "cache"),
                log_path=os.path.join(self.tmp, "cache", "install.log"),
            )
            session.launch()
        self.addCleanup(lambda: session.proc.poll() is None and session.proc.kill())
        self.assertEqual(os.getpgid(session.proc.pid), session.proc.pid)
        self.assertNotEqual(os.getpgid(session.proc.pid), os.getpgrp())

        session.terminate()

        self.assertEqual(received, [])
        self.assertEqual(session.proc.returncode, -signal.SIGTERM)

    def test_the_session_has_no_recipe_file_to_clean_up(self):
        self.assertFalse(hasattr(FishermanSession, "cleanup_recipe_file"))


class FishermanSessionStdinTests(unittest.TestCase):
    """fisherman reads the recipe from stdin (`fisherman -`, fisherman#276):
    the passphrase never touches the disk or argv."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)
        self.cache_dir = os.path.join(self.tmp, "cache")

    def _session(self, popen, **kw):
        return FishermanSession(
            _RECIPE, in_flatpak=False, stage_base=self.tmp, cache_dir=self.cache_dir,
            host_path=os.path.join(self.cache_dir, "fisherman"),
            log_path=os.path.join(self.cache_dir, "install.log"),
            popen=popen, **kw)

    def test_the_recipe_is_written_to_stdin_and_closed(self):
        popen = MagicMock(side_effect=lambda argv, **kw: _fake_popen())
        session = self._session(popen)
        argv = session.launch()
        self.assertIs(popen.call_args.kwargs.get("stdin"), subprocess.PIPE)
        written = session.proc.stdin.write.call_args.args[0]
        self.assertEqual(__import__("json").loads(written), _RECIPE)
        session.proc.stdin.close.assert_called_once()
        self.assertTrue(argv[-1].endswith(" -; exit $?"), argv[-1])
        self.assertNotIn("s3cret", " ".join(argv))

    def test_no_file_holds_the_recipe(self):
        session = self._session(lambda argv, **kw: _fake_popen())
        session.launch()
        for root, _dirs, files in os.walk(self.tmp):
            for name in files:
                with open(os.path.join(root, name), errors="replace") as fh:
                    self.assertNotIn("s3cret", fh.read(), name)

    def test_a_wrapper_that_already_died_is_not_an_exception(self):
        def popen(argv, **kw):
            proc = _fake_popen()
            proc.stdin.write.side_effect = BrokenPipeError()
            return proc
        session = self._session(popen)
        self.assertIsNotNone(session.launch())
        session.proc.stdin.close.assert_called_once()

    def test_a_real_wrapper_reads_the_recipe_on_stdin(self):
        """The real bash wrapper, with the escalation replaced by `cat`:
        what fisherman would read on stdin comes back on its stdout."""
        with patch("bootc_installer.utils.fisherman_runner.build_argv",
                   return_value=["bash", "-c", "cat -; exit $?"]):
            session = self._session(None)
            session.launch()
        self.assertEqual(session.proc.wait(timeout=10), 0)
        self.assertEqual(json.loads("".join(session.drain_remaining())), _RECIPE)

    def test_live_media_uses_sudo_and_an_installed_host_pkexec(self):
        argvs = {}
        for use_sudo in (True, False):
            popen = MagicMock(side_effect=lambda argv, **kw: _fake_popen())
            self._session(popen, use_sudo=use_sudo).launch()
            argvs[use_sudo] = popen.call_args.args[0][-1]
        self.assertTrue(argvs[True].startswith("sudo -n /usr/local/bin/fisherman -"))
        self.assertTrue(argvs[False].startswith("pkexec /usr/local/bin/fisherman -"))


class RecipeIsDroppedTests(unittest.TestCase):
    """#316: the recipe holds the passphrase; the session kept it for the
    life of the process."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)
        self.cache_dir = os.path.join(self.tmp, "cache")

    def _session(self, popen):
        return FishermanSession(
            _RECIPE, in_flatpak=False, stage_base=self.tmp, cache_dir=self.cache_dir,
            host_path=os.path.join(self.cache_dir, "fisherman"),
            log_path=os.path.join(self.cache_dir, "install.log"),
            popen=popen)

    def test_the_recipe_is_dropped_after_the_write_to_stdin(self):
        session = self._session(lambda argv, **kw: _fake_popen())
        session.launch()
        self.assertIsNone(session._recipe)
        self.assertNotIn("s3cret", repr(vars(session)))

    def test_the_recipe_is_dropped_when_the_write_fails(self):
        def popen(argv, **kw):
            proc = _fake_popen()
            proc.stdin.write.side_effect = BrokenPipeError()
            return proc
        session = self._session(popen)
        session.launch()
        self.assertIsNone(session._recipe)


class RecoveryKeyRedactionTests(unittest.TestCase):
    """#316: the key is on the recovery-key page and nowhere else."""

    KEY = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf"

    def _log(self):
        return "\n".join([
            '{"type":"step","step":8,"total_steps":9,"step_name":"Enrolling TPM2"}',
            '{"type":"recovery_key","key":"' + self.KEY + '"}',
            '{"type": "recovery_key", "key": "' + self.KEY + '", "message": "keep"}',
            "Recovery key: " + self.KEY,
            "systemd-cryptenroll: recovery key is " + self.KEY + " (stderr)",
            '{"type":"complete","message":"Installation complete!"}',
            "",
        ])

    def test_every_form_of_the_key_is_removed(self):
        from bootc_installer.utils.fisherman_session import REDACTED, redact_recovery_key
        out = redact_recovery_key(self._log(), self.KEY)
        self.assertNotIn(self.KEY, out)
        self.assertEqual(out.count(REDACTED), 4)
        # The rest of the log is what fisherman wrote.
        self.assertIn('"step_name":"Enrolling TPM2"', out)
        self.assertIn('"message": "keep"', out)
        self.assertIn('"type":"complete"', out)
        self.assertEqual(len(out.split("\n")), len(self._log().split("\n")))

    def test_events_are_redacted_without_knowing_the_key(self):
        """The log dialog reads the file with no session in hand."""
        from bootc_installer.utils.fisherman_session import redact_recovery_key
        out = redact_recovery_key(self._log())
        for line in out.split("\n")[1:4]:
            self.assertNotIn(self.KEY, line)

    def test_a_key_field_of_another_event_is_left_alone(self):
        from bootc_installer.utils.fisherman_session import redact_recovery_key
        line = '{"type":"info","key":"value","message":"x"}'
        self.assertEqual(redact_recovery_key(line), line)

    def test_empty_text_and_empty_key(self):
        from bootc_installer.utils.fisherman_session import redact_recovery_key
        self.assertEqual(redact_recovery_key(""), "")
        self.assertEqual(redact_recovery_key("plain line", ""), "plain line")

    def test_read_log_redacted(self):
        from bootc_installer.utils.fisherman_session import read_log_redacted
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "log")
            with open(path, "w") as fh:
                fh.write(self._log())
            self.assertNotIn(self.KEY, read_log_redacted(path, self.KEY))
            self.assertIsNone(read_log_redacted(os.path.join(tmp, "absent")))

    def test_scrub_rewrites_the_file_and_keeps_its_mode(self):
        from bootc_installer.utils.fisherman_session import scrub_log_file
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "log")
            fd = os.open(path, os.O_WRONLY | os.O_CREAT, 0o600)
            os.write(fd, self._log().encode())
            os.close(fd)
            self.assertTrue(scrub_log_file(path, self.KEY))
            with open(path) as fh:
                text = fh.read()
            self.assertNotIn(self.KEY, text)
            self.assertIn('"type":"complete"', text)
            self.assertEqual(os.stat(path).st_mode & 0o777, 0o600)

    def test_scrub_of_a_missing_log_is_not_an_error(self):
        from bootc_installer.utils.fisherman_session import scrub_log_file
        self.assertTrue(scrub_log_file("/nonexistent/dir/install.log", self.KEY))

    def test_scrub_removes_a_log_it_cannot_rewrite(self):
        """A missing log is better than a key on disk."""
        from bootc_installer.utils import fisherman_session
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "log")
            with open(path, "w") as fh:
                fh.write(self._log())
            real_open = os.open

            def refuse(p, flags, *a, **kw):
                if p == path and flags & os.O_TRUNC:
                    raise PermissionError("read-only")
                return real_open(p, flags, *a, **kw)

            with patch.object(fisherman_session.os, "open", side_effect=refuse):
                self.assertTrue(fisherman_session.scrub_log_file(path, self.KEY))
            self.assertFalse(os.path.exists(path))

    def test_scrub_does_not_follow_a_symlink(self):
        from bootc_installer.utils.fisherman_session import scrub_log_file
        with tempfile.TemporaryDirectory() as tmp:
            target = os.path.join(tmp, "target")
            with open(target, "w") as fh:
                fh.write(self._log())
            link = os.path.join(tmp, "log")
            os.symlink(target, link)
            scrub_log_file(link, self.KEY)
            with open(target) as fh:
                self.assertIn(self.KEY, fh.read(), "the link's target was rewritten")
            self.assertFalse(os.path.lexists(link))


class RequestCancelTests(unittest.TestCase):
    """The Cancel button's signal: sent to the wrapper's group, no wait."""

    def _session(self, proc):
        session = FishermanSession(_RECIPE, in_flatpak=False)
        session.proc = proc
        return session

    def test_signals_the_group_and_does_not_wait(self):
        proc = _fake_popen(pid=4242, poll_sequence=(None,))
        session = self._session(proc)
        with patch("bootc_installer.utils.fisherman_session.os.killpg") as killpg:
            self.assertTrue(session.request_cancel())
        killpg.assert_called_once_with(4242, signal.SIGTERM)
        proc.wait.assert_not_called()

    def test_nothing_to_cancel_after_exit_or_before_launch(self):
        session = self._session(_fake_popen(poll_sequence=(0,)))
        with patch("bootc_installer.utils.fisherman_session.os.killpg") as killpg:
            self.assertFalse(session.request_cancel())
            self.assertFalse(self._session(None).request_cancel())
        killpg.assert_not_called()

    def test_falls_back_to_the_wrapper_when_the_group_is_gone(self):
        proc = _fake_popen(poll_sequence=(None,))
        session = self._session(proc)
        with patch("bootc_installer.utils.fisherman_session.os.killpg",
                   side_effect=ProcessLookupError()):
            self.assertTrue(session.request_cancel())
        proc.terminate.assert_called_once()


class _FailingStream:
    """A stdout pipe whose read fails after its first line."""

    def __init__(self, first, error):
        self._first, self._error = first, error

    def __iter__(self):
        yield self._first
        raise self._error


class _RefusingLog:
    """A log file that refuses every write, and cannot be closed."""

    def __init__(self):
        self.closed_calls = 0

    def write(self, _text):
        raise OSError("no space left on device")

    def flush(self):
        pass

    def close(self):
        self.closed_calls += 1
        raise OSError("close failed")


class FishermanSessionFailurePathTests(unittest.TestCase):
    """The install must not stop because its log, its pipes or its wrapper
    misbehave: each failure is logged and the session carries on."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)
        self.log_path = os.path.join(self.tmp, "fisherman-output.log")

    def _session(self, popen=None):
        return FishermanSession(
            _RECIPE, in_flatpak=False, stage_base=self.tmp, cache_dir=self.tmp,
            host_path=os.path.join(self.tmp, "fisherman"), log_path=self.log_path,
            popen=popen or (lambda argv, **kw: _fake_popen()))

    def test_a_stale_log_that_cannot_be_removed_does_not_stop_the_run(self):
        # A directory at the log path: unlink fails with an OSError that is
        # not FileNotFoundError.
        os.mkdir(self.log_path)
        session = self._session()
        session._reset_log_file()
        self.assertTrue(os.path.isdir(self.log_path))

    def test_a_log_that_cannot_be_made_private_is_not_opened(self):
        open(self.log_path, "w").close()
        session = self._session()
        with patch("bootc_installer.utils.fisherman_session.os.fchmod",
                   side_effect=OSError("read-only")), \
                patch("bootc_installer.utils.fisherman_session.os.close") as close:
            self.assertIsNone(session._create_private_log())
        close.assert_called_once()

    def test_the_log_is_closed_when_the_process_cannot_start(self):
        def popen(argv, **kw):
            raise FileNotFoundError("no bash")
        log = MagicMock()
        session = self._session(popen)
        with patch.object(FishermanSession, "_create_private_log", return_value=log):
            with self.assertRaises(FileNotFoundError):
                session.launch()
        log.close.assert_called_once()

    def test_a_log_that_stops_accepting_writes_does_not_lose_the_lines(self):
        log = _RefusingLog()
        session = self._session()
        session._read_output(io.BytesIO(b"one\ntwo\n"), log)
        # Writing failed once, the log was dropped, and both lines still
        # reached the page.
        self.assertEqual(session.read_new_lines(), ["one", "two"])
        self.assertEqual(log.closed_calls, 0)

    def test_a_pipe_that_fails_to_read_keeps_the_lines_before_it(self):
        log = _RefusingLog()
        log.write = lambda _text: None
        session = self._session()
        session._read_output(_FailingStream(b"before\n", OSError("EIO")), log)
        self.assertEqual(session.read_new_lines(), ["before"])
        self.assertEqual(log.closed_calls, 1)

    def test_a_read_error_closes_a_log_that_will_not_close(self):
        log = _RefusingLog()
        log.write = lambda _text: None
        session = self._session()
        session._read_output(_FailingStream(b"x\n", ValueError("closed")), log)
        self.assertEqual(log.closed_calls, 1)

    def test_a_wrapper_without_stdin_is_given_no_recipe(self):
        session = self._session()
        session.proc = MagicMock(stdin=None)
        session._write_recipe()
        self.assertEqual(session._recipe, _RECIPE)

    def test_a_stdin_that_will_not_close_still_drops_the_recipe(self):
        session = self._session()
        session.proc = MagicMock()
        session.proc.stdin.close.side_effect = OSError("EBADF")
        session._write_recipe()
        self.assertIsNone(session._recipe)

    def test_drain_does_not_wait_forever_on_a_pipe_a_child_holds_open(self):
        session = self._session()
        session.DRAIN_TIMEOUT = 0.05
        session._reader = MagicMock()
        session._reader.is_alive.return_value = True
        session._lines.put("late")
        self.assertEqual(session.drain_remaining(), ["late"])
        session._reader.join.assert_called_once_with(timeout=0.05)

    def test_scrub_log_removes_the_session_log_key(self):
        key = "ABCD-EFGH-IJKL"
        with open(self.log_path, "w") as fh:
            fh.write("key is " + key + "\n")
        self.assertTrue(self._session().scrub_log(key))
        if os.path.exists(self.log_path):
            with open(self.log_path) as fh:
                self.assertNotIn(key, fh.read())

    def test_cancel_reports_no_signal_when_nothing_can_be_signalled(self):
        proc = _fake_popen(poll_sequence=(None,))
        proc.terminate.side_effect = OSError("EPERM")
        session = self._session()
        session.proc = proc
        with patch("bootc_installer.utils.fisherman_session.os.killpg",
                   side_effect=ProcessLookupError()):
            self.assertFalse(session.request_cancel())

    def test_terminate_survives_a_wrapper_that_cannot_be_signalled(self):
        proc = _fake_popen(poll_sequence=(None,))
        proc.terminate.side_effect = OSError("EPERM")
        session = self._session()
        session.proc = proc
        with patch("bootc_installer.utils.fisherman_session.os.killpg",
                   side_effect=ProcessLookupError()):
            session.terminate()  # must not raise
        proc.wait.assert_called_once()
