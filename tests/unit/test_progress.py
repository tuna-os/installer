"""Unit tests for progress.py — no display required."""
import os
import sys
import types
import unittest
from unittest.mock import MagicMock, patch


# Ensure the repo root is on the path so imports work without installation.
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", ".."))


def _mock_gtk_imports():
    """Inject mock GTK modules so progress.py can be imported without a display."""
    mocks = {}
    for name in [
        "gi", "gi.repository", "gi.repository.Gdk", "gi.repository.Gio",
        "gi.repository.GLib", "gi.repository.Gtk", "gi.repository.Adw",
        "gi.repository.Pango", "gi.repository.GdkPixbuf",
        "bootc_installer.utils.run_async",
    ]:
        mocks[name] = MagicMock()
    # gi.require_version must be a callable no-op
    mocks["gi"].require_version = MagicMock()
    return mocks


class TestFishermanArgvDirect(unittest.TestCase):
    """_fisherman_argv_direct returns the argv that FishermanSession runs:
    bash, on the host in a Flatpak, with fisherman's output on the pipe."""

    @classmethod
    def setUpClass(cls):
        with patch.dict("sys.modules", _mock_gtk_imports()):
            import importlib
            import bootc_installer.views.progress as mod
            # Force a fresh load with mocked GTK in case cached without mocks
            if not hasattr(mod, "_fisherman_argv_direct"):
                importlib.reload(mod)
            cls.mod = mod

    def _argv(self, in_flatpak: bool, live: bool):
        """The argv for a host that fisherman's probe calls live or not."""
        self.mod._IN_FLATPAK = in_flatpak
        with patch("bootc_installer.core.system.Systeminfo.is_live", return_value=live):
            return self.mod._fisherman_argv_direct()

    def _script(self, argv: list) -> str:
        """Return the shell script string from an argv (element after '-c')."""
        idx = argv.index("-c")
        return argv[idx + 1]

    def test_returns_list_of_strings(self):
        argv = self._argv(False, False)
        self.assertIsInstance(argv, list)
        self.assertTrue(all(isinstance(a, str) for a in argv))

    def test_the_recipe_is_read_from_stdin(self):
        """fisherman reads the recipe from stdin (`fisherman -`): no path is
        passed, so no recipe file can exist to be passed."""
        for flatpak, live in ((False, False), (False, True), (True, False)):
            with self.subTest(flatpak=flatpak, live=live):
                argv = self._argv(flatpak, live)
                self.assertEqual(argv[-2], "-c")
                self.assertRegex(self._script(argv), r'fisherman"? -;')
                self.assertNotIn(".json", " ".join(argv))

    def test_flatpak_normal_runs_bash_on_host(self):
        """Flatpak: bash runs on the host, where fisherman is."""
        with patch.dict(os.environ, {}, clear=False):
            os.environ.pop("BOOTC_TEST", None)
            argv = self._argv(in_flatpak=True, live=False)
        self.assertEqual(argv[0], "flatpak-spawn")
        self.assertIn("--host", argv)
        self.assertIn("bash", argv)
        script = self._script(argv)
        self.assertIn("pkexec", script)
        self.assertNotIn("flatpak-spawn", script)

    def test_flatpak_bootc_test(self):
        """BOOTC_TEST env: uses sudo with custom fisherman path on the host."""
        with patch.dict(os.environ, {"BOOTC_TEST": "1", "BOOTC_FISHERMAN_PATH": "/custom/fisherman"}):
            argv = self._argv(in_flatpak=True, live=False)
        self.assertEqual(argv[0], "flatpak-spawn")
        self.assertIn("--host", argv)
        script = self._script(argv)
        self.assertIn("sudo", script)
        self.assertIn("/custom/fisherman", script)
        self.assertNotIn("flatpak-spawn", script)

    def test_live_media_uses_sudo(self):
        argv = self._argv(in_flatpak=False, live=True)
        self.assertEqual(argv[0], "bash")
        script = self._script(argv)
        self.assertTrue(script.startswith("sudo -n /usr/local/bin/fisherman -;"), script)

    def test_an_installed_host_uses_pkexec(self):
        """An installed bootc desktop is not live media, whatever
        /run/ostree-booted says: that file is on every ostree host."""
        argv = self._argv(in_flatpak=False, live=False)
        self.assertEqual(argv[0], "bash")
        script = self._script(argv)
        self.assertIn("pkexec", script)
        self.assertIn("/usr/local/bin/fisherman", script)

    def test_the_script_does_not_redirect_to_the_log(self):
        """A shell `>` truncates install.log, which keeps every run, and
        writes the recovery key to it (#457)."""
        for flatpak in (False, True):
            script = self._script(self._argv(flatpak, False))
            self.assertNotIn(">", script)
            self.assertNotIn(self.mod._FISHERMAN_LOG_PATH, script)

    def test_the_page_uses_the_log_path_of_the_runner(self):
        from bootc_installer.utils import fisherman_runner
        self.assertEqual(self.mod._FISHERMAN_LOG_PATH, fisherman_runner.LOG_PATH)


class TestStagingPathIsPrivate(unittest.TestCase):
    """_path_is_private gates the binary that gets handed to pkexec.

    The staged copy of fisherman is executed as root, so any path component
    another account can influence is a privilege-escalation primitive. These
    cover the cases the check exists to reject; the same-uid race is NOT
    covered because no stat-then-exec check can close it.
    """

    @classmethod
    def setUpClass(cls):
        with patch.dict("sys.modules", _mock_gtk_imports()):
            import importlib
            import bootc_installer.views.progress as mod
            if not hasattr(mod, "_path_is_private"):
                importlib.reload(mod)
            cls.mod = mod

    def setUp(self):
        import tempfile
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)

    def test_missing_path_is_allowed(self):
        """We are about to create it; absent is not suspicious."""
        self.assertTrue(self.mod._path_is_private(os.path.join(self.tmp, "nope")))

    def test_private_file_is_allowed(self):
        path = os.path.join(self.tmp, "fisherman")
        with open(path, "w"):
            pass
        os.chmod(path, 0o700)
        self.assertTrue(self.mod._path_is_private(path))

    def test_world_writable_is_rejected(self):
        """The pre-created-directory attack: someone else owns where we stage."""
        path = os.path.join(self.tmp, "cache")
        os.mkdir(path)
        os.chmod(path, 0o777)
        self.assertFalse(self.mod._path_is_private(path))

    def test_group_writable_is_rejected(self):
        path = os.path.join(self.tmp, "cache")
        os.mkdir(path)
        os.chmod(path, 0o775)
        self.assertFalse(self.mod._path_is_private(path))

    def test_symlink_is_rejected(self):
        """lstat, not stat: a symlink must not be followed to a 'safe' target."""
        target = os.path.join(self.tmp, "target")
        os.mkdir(target)
        os.chmod(target, 0o700)
        link = os.path.join(self.tmp, "link")
        os.symlink(target, link)
        self.assertFalse(self.mod._path_is_private(link))

    def test_foreign_owner_is_rejected(self):
        path = os.path.join(self.tmp, "cache")
        os.mkdir(path)
        os.chmod(path, 0o755)
        st = os.stat(path)
        fake = os.stat_result((st.st_mode, st.st_ino, st.st_dev, st.st_nlink,
                               st.st_uid + 1, st.st_gid, st.st_size,
                               int(st.st_atime), int(st.st_mtime), int(st.st_ctime)))
        with patch.object(self.mod.os, "lstat", return_value=fake):
            self.assertFalse(self.mod._path_is_private(path))

    def test_check_mode_false_tolerates_group_writable(self):
        """The stage BASE is $HOME, which is 0775 under user-private groups.

        Refusing to install over that would be a false positive, so ownership
        alone gates the base; the directories we create ourselves get the
        full check.
        """
        path = os.path.join(self.tmp, "home")
        os.mkdir(path)
        os.chmod(path, 0o775)
        self.assertFalse(self.mod._path_is_private(path))
        self.assertTrue(self.mod._path_is_private(path, check_mode=False))


class TestStageBaseIsNotWorldWritable(unittest.TestCase):
    """The HOME fallback must never be a world-writable directory.

    It used to be "/tmp", which put the pkexec target somewhere every local
    user can write — no same-user code execution needed to substitute it.
    """

    def test_fallback_is_not_tmp(self):
        import importlib
        with patch.dict("sys.modules", _mock_gtk_imports()):
            with patch.dict(os.environ, {}, clear=True):
                import bootc_installer.views.progress as mod
                importlib.reload(mod)
                base = mod._FISHERMAN_STAGE_BASE
                self.assertNotEqual(base, "/tmp")
                self.assertFalse(mod._FISHERMAN_HOST_PATH.startswith("/tmp/"))
                self.assertEqual(base, f"/run/user/{os.getuid()}")
        # patch.dict restores sys.modules on exit, so the reloaded module is
        # dropped and later imports get a clean one.


class TestMediaStreamReadiness(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with patch.dict("sys.modules", _mock_gtk_imports()):
            import importlib
            import bootc_installer.views.progress as mod
            if not hasattr(mod, "_media_stream_is_prepared"):
                importlib.reload(mod)
            cls.mod = mod

    def test_none_media_stream_is_not_prepared(self):
        self.assertFalse(self.mod._media_stream_is_prepared(None))

    def test_media_stream_readiness_uses_is_prepared(self):
        media_stream = MagicMock()
        media_stream.is_prepared.return_value = False
        self.assertFalse(self.mod._media_stream_is_prepared(media_stream))
        media_stream.is_prepared.return_value = True
        self.assertTrue(self.mod._media_stream_is_prepared(media_stream))


class TestFriendlySubstep(unittest.TestCase):
    """Tests for _friendly_substep — a pure string function; no GTK required."""

    def setUp(self):
        import importlib
        # Remove cached module so we get a fresh import with mocked GTK.
        for key in list(sys.modules.keys()):
            if "bootc_installer.views.progress" in key:
                sys.modules.pop(key)
        with patch.dict("sys.modules", _mock_gtk_imports()):
            mod = importlib.import_module("bootc_installer.views.progress")
        self.fn = mod._friendly_substep

    def test_layer_progress_pattern(self):
        result = self.fn("Pulling image: layer 23/71")
        assert "23" in result
        assert "71" in result

    def test_pulling_container_image(self):
        result = self.fn("Pulling container image")
        assert result != "Pulling container image"  # was mapped
        assert "Download" in result or "download" in result

    def test_pulling_image_fallback(self):
        result = self.fn("Pulling image sha256:abc123")
        assert result != "Pulling image sha256:abc123"  # was mapped

    def test_unknown_passthrough(self):
        result = self.fn("Some totally unknown substep message")
        assert result == "Some totally unknown substep message"

    def test_fstrim_message(self):
        result = self.fn("Running fstrim on /mnt/target")
        assert result != "Running fstrim on /mnt/target"  # was mapped


class TestLogLineForDisplay(unittest.TestCase):
    """The log pane shows fisherman events as readable lines, not raw JSON."""

    def setUp(self):
        import importlib
        for key in list(sys.modules.keys()):
            if "bootc_installer.views.progress" in key:
                sys.modules.pop(key)
        with patch.dict("sys.modules", _mock_gtk_imports()):
            mod = importlib.import_module("bootc_installer.views.progress")
        self.fn = mod._log_line_for_display

    def test_step_event_is_rendered(self):
        line = ('{"type": "step", "step": 5, "total_steps": 8, '
                '"step_name": "Installing OS", "cumulative_pct": 1, "weight_pct": 87}')
        self.assertEqual(self.fn(line), "[5/8] Installing OS")

    def test_substep_event_is_rendered(self):
        line = '{"type": "substep", "message": "Pulling image: layer 18/71"}'
        self.assertEqual(self.fn(line), "  Pulling image: layer 18/71")

    def test_no_json_reaches_the_pane_for_the_transcript(self):
        path = os.path.join(os.path.dirname(__file__), "..", "..",
                            "shared", "progress", "dry-run-transcript.ndjson")
        with open(path, encoding="utf-8") as fh:
            for line in fh.read().splitlines():
                if line.strip():
                    self.assertFalse(self.fn(line).lstrip().startswith("{"), line)

    def test_non_event_line_is_verbatim(self):
        self.assertEqual(self.fn("mkfs.xfs: warning"), "mkfs.xfs: warning")


class TestDemoTranscript(unittest.TestCase):
    """BOOTC_DEMO replays the shared dry-run transcript, not a private table."""

    def setUp(self):
        import importlib
        for key in list(sys.modules.keys()):
            if "bootc_installer.views.progress" in key:
                sys.modules.pop(key)
        with patch.dict("sys.modules", _mock_gtk_imports()):
            self.mod = importlib.import_module("bootc_installer.views.progress")

    def test_demo_reads_the_shared_transcript(self):
        repo = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", ".."))
        self.assertEqual(
            str(self.mod._DEMO_TRANSCRIPT),
            os.path.join(repo, "shared", "progress", "dry-run-transcript.ndjson"))
        lines = self.mod._load_demo_transcript()
        self.assertTrue(lines)
        self.assertTrue(all(ln.startswith("{") for ln in lines))

    def test_meson_installs_the_transcript(self):
        meson = os.path.join(os.path.dirname(__file__), "..", "..",
                             "shared", "python", "meson.build")
        with open(meson) as fh:
            self.assertIn("'../progress/dry-run-transcript.ndjson'", fh.read())

    def test_missing_transcript_is_empty_not_a_crash(self):
        self.assertEqual(self.mod._load_demo_transcript("/nonexistent/x.ndjson"), [])

    def test_demo_drives_the_parser_to_completion(self):
        from bootc_shared import progress as progress_parser
        state = progress_parser.new_progress_state()
        last = None
        for line in self.mod._load_demo_transcript():
            last = progress_parser.apply_progress_event(line, state) or last
        self.assertTrue(last["complete"])
        self.assertEqual(last["fraction"], 1.0)


def _load_progress_module(module_name: str):
    """Load bootc_installer/views/progress.py with real class attributes under mock GTK."""
    import importlib.util

    class _Template:
        def __call__(self, *args, **kwargs):
            return lambda klass: klass

        def Child(self, *args, **kwargs):
            return None

    mocks = _mock_gtk_imports()
    mocks["gi.repository.Gtk"].Template = _Template()
    mocks["gi.repository.Gtk"].Box = object
    mocks["gi.repository"].Gtk = mocks["gi.repository.Gtk"]
    path = os.path.join(
        os.path.dirname(__file__), "..", "..", "bootc_installer", "views", "progress.py"
    )
    with patch.dict("sys.modules", mocks):
        spec = importlib.util.spec_from_file_location(module_name, path)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
    return mod


class TestTerminateBeforeInstall(unittest.TestCase):
    """The Exit Installer dialog calls terminate() and then quit(). If
    terminate() raises, quit() never runs and Exit only closes the dialog."""

    @classmethod
    def setUpClass(cls):
        # Loaded under its own name so the real class does not leak into the
        # MagicMock-based imports the other test classes share.
        cls.BootcProgress = _load_progress_module("_progress_terminate_test").BootcProgress

    def test_terminate_without_fisherman_returns_cleanly(self):
        view = self.BootcProgress.__new__(self.BootcProgress)
        view._BootcProgress__session = None
        view._video_fallback_timeout_id = None
        view._BootcProgress__hide_video_spinner = MagicMock()

        view.terminate()


if __name__ == "__main__":
    unittest.main()


class TestFailureReport(unittest.TestCase):
    """What the installer's own log gets when fisherman exits non-zero (#64)."""

    @classmethod
    def setUpClass(cls):
        with patch.dict("sys.modules", _mock_gtk_imports()):
            import importlib
            import bootc_installer.views.progress as mod
            if not hasattr(mod, "failure_report"):
                importlib.reload(mod)
            cls.mod = mod

    def test_names_the_exit_code_and_the_error(self):
        lines = self.mod.failure_report(
            1, {"message": "partitioning disk: exit status 1",
                "code": "disk_not_disk", "field": "disk"}, ["a", "b"])
        self.assertEqual(lines[0], "fisherman exited with code 1")
        self.assertIn("partitioning disk: exit status 1", lines[1])
        self.assertIn("code=disk_not_disk", lines[1])
        self.assertIn("field=disk", lines[1])
        self.assertEqual(lines[-2:], ["  a", "  b"])

    def test_names_the_step_the_disk_and_the_cleanup(self):
        """tuna-os/fisherman#449: the log says which step ran, whether
        the disk changed and what the teardown did."""
        key = "abcd-efgh-ijkl-mnop"
        lines = self.mod.failure_report(
            1, {"message": "LUKS open: exit status 2", "code": "luks_failed", "field": "",
                "step_id": "luks", "disk_changed": True,
                "cleanup": {"status": "timed_out", "message": "close " + key}}, [],
            recovery_key=key)
        self.assertEqual(lines[2], "fisherman error: step=luks, disk_changed=yes, "
                                   "cleanup=timed_out: close [redacted]")
        older = self.mod.failure_report(1, {"message": "m", "code": "", "field": "",
                                            "step_id": "", "disk_changed": None,
                                            "cleanup": None}, [])
        self.assertFalse(any("disk_changed" in line for line in older))

    def test_says_when_there_was_no_error_event(self):
        lines = self.mod.failure_report(137, None, [])
        self.assertEqual(lines[0], "fisherman exited with code 137")
        self.assertIn("no error event", lines[1])

    def test_keeps_the_last_twenty_lines(self):
        tail = [f"line {n}" for n in range(50)]
        lines = self.mod.failure_report(1, None, tail)
        body = [line for line in lines if line.startswith("  line ")]
        self.assertEqual(len(body), 20)
        self.assertEqual(body[0], "  line 30")
        self.assertEqual(body[-1], "  line 49")

    def test_the_recovery_key_is_redacted(self):
        key = "abcd-efgh-ijkl-mnop"
        tail = [
            '{"type":"recovery_key","key":"%s"}' % key,
            "Recovery key: " + key,
            "cryptsetup: enrolled " + key + " in slot 1",
        ]
        error = {"message": "enrol failed for " + key, "code": "", "field": ""}
        text = "\n".join(self.mod.failure_report(1, error, tail, recovery_key=key))
        self.assertNotIn(key, text)
        self.assertIn("[redacted]", text)


class TestEtaTracker(unittest.TestCase):
    """EtaTracker: the time left must not grow on a stall or jump on tiny ticks."""

    def setUp(self):
        import importlib
        for key in list(sys.modules.keys()):
            if "bootc_installer.views.progress" in key:
                sys.modules.pop(key)
        with patch.dict("sys.modules", _mock_gtk_imports()):
            mod = importlib.import_module("bootc_installer.views.progress")
        self.mod = mod
        self.tracker = mod.EtaTracker()

    def test_first_estimate_is_linear_extrapolation(self):
        # 25% in 100 s: 300 s left.
        self.assertEqual(self.tracker.update(0.25, 100.0), 300)

    def test_no_estimate_before_five_percent_or_five_seconds(self):
        self.assertIsNone(self.tracker.update(0.04, 100.0))
        self.assertIsNone(self.tracker.update(0.5, 4.0))

    def test_stuck_bar_counts_down_instead_of_growing(self):
        first = self.tracker.update(0.23, 180.0)
        # The bar stays at 23% for 10 minutes; naive elapsed/fraction grows.
        later = self.tracker.update(0.23, 780.0)
        self.assertLessEqual(later, first)
        self.assertEqual(later, first - 600)

    def test_stuck_bar_counts_down_by_the_time_passed(self):
        first = self.tracker.update(0.5, 100.0)  # 100 s left
        self.assertEqual(self.tracker.update(0.5, 130.0), first - 30)

    def test_stuck_bar_returns_none_when_countdown_reaches_zero(self):
        self.tracker.update(0.23, 180.0)  # 602 s left
        self.assertIsNone(self.tracker.update(0.23, 782.0))
        self.assertIsNone(self.tracker.update(0.23, 1000.0))

    def test_small_advance_after_long_stall_does_not_jump_by_large_factor(self):
        # Before exhaustion: 23% at 180 s -> 602 s; at 700 s -> 82 s left.
        self.tracker.update(0.23, 180.0)
        before = self.tracker.update(0.23, 700.0)
        self.assertEqual(before, 82)
        after = self.tracker.update(0.231, 701.0)
        self.assertIsNotNone(after)
        self.assertLessEqual(after, before * 2)

        # After exhaustion: 23% at 1000 s -> None; 23.1% at 1001 s must not jump
        # to ~55 min (3332 s).
        exhausted = self.mod.EtaTracker()
        exhausted.update(0.23, 180.0)
        self.assertIsNone(exhausted.update(0.23, 1000.0))
        resumed = exhausted.update(0.231, 1001.0)
        self.assertIsNotNone(resumed)
        self.assertLess(resumed, 120)

    def test_bar_moving_backwards_continues_countdown_without_jumping(self):
        first = self.tracker.update(0.5, 100.0)  # 100 s left
        self.assertEqual(self.tracker.update(0.4, 120.0), first - 20)
        # Recovering below the previous high-water mark (0.45 < 0.5) must not re-estimate.
        self.assertEqual(self.tracker.update(0.45, 130.0), first - 30)

    def test_complete_fraction_returns_none(self):
        self.tracker.update(0.5, 100.0)
        self.assertIsNone(self.tracker.update(1.0, 200.0))

    def test_advancing_bar_may_revise_the_estimate(self):
        self.tracker.update(0.5, 100.0)
        # A slower later part: the bar moved, so the estimate may rise.
        self.assertEqual(self.tracker.update(0.6, 300.0), 200)

    def test_reset_forgets_the_previous_estimate(self):
        self.tracker.update(0.5, 100.0)
        self.tracker.reset()
        self.assertEqual(self.tracker.update(0.25, 100.0), 300)


class TestProgressViewEtaAndTemplate(unittest.TestCase):
    """BootcProgress wires EtaTracker and progress.blp omits video placeholder copy."""

    @classmethod
    def setUpClass(cls):
        mod = _load_progress_module("_progress_eta_test")
        cls.mod = mod
        cls.BootcProgress = mod.BootcProgress

    def _make_view(self):
        view = self.BootcProgress.__new__(self.BootcProgress)
        view._BootcProgress__eta = self.mod.EtaTracker()
        view._BootcProgress__start_time = 100.0
        view._BootcProgress__elapsed_timer_id = None
        view._BootcProgress__last_fraction = 0.0
        view.progress_eta = MagicMock()
        view.progress_elapsed = MagicMock()
        return view

    def test_update_eta_uses_tracker_and_clears_when_exhausted(self):
        view = self._make_view()
        with patch.object(self.mod.time, "monotonic", return_value=280.0):
            view._BootcProgress__update_eta(0.23)
        view.progress_eta.set_label.assert_called_with("~10 min remaining")

        with patch.object(self.mod.time, "monotonic", return_value=1100.0):
            view._BootcProgress__update_eta(0.23)
        view.progress_eta.set_label.assert_called_with("")

    def test_start_elapsed_timer_resets_eta_tracker(self):
        view = self._make_view()
        view._BootcProgress__eta.update(0.5, 100.0)
        self.assertIsNotNone(view._BootcProgress__eta._fraction)

        with patch.object(self.mod.GLib, "timeout_add", return_value=42):
            view._BootcProgress__start_elapsed_timer()
        self.assertIsNone(view._BootcProgress__eta._fraction)

    def test_step_counter_follows_step_events(self):
        from bootc_shared.progress import new_progress_state

        view = self._make_view()
        view.progress_step = MagicMock()
        view.progressbar = MagicMock()
        view.progressbar_text = MagicMock()
        view.progress_percentage = MagicMock()
        view.progress_substep = MagicMock()
        view._BootcProgress__start_time = None
        view._BootcProgress__progress_state = new_progress_state()

        view._BootcProgress__show_step_count()
        view.progress_step.set_visible.assert_called_with(False)

        view._BootcProgress__parse_progress_line(
            '{"type":"step","step":2,"total_steps":7,"step_name":"Format"}')
        view.progress_step.set_label.assert_called_with("Step 2 of 7")
        view.progress_step.set_visible.assert_called_with(True)

        view._BootcProgress__progress_state = new_progress_state()
        view._BootcProgress__show_step_count()
        view.progress_step.set_visible.assert_called_with(False)

    def test_progress_blp_omits_video_placeholder_copy(self):
        blp_path = os.path.join(
            os.path.dirname(__file__), "..", "..", "bootc_installer", "gtk", "progress.blp"
        )
        with open(blp_path, encoding="utf-8") as fh:
            text = fh.read()
        self.assertNotIn("Installation Video Coming Soon!", text)
        self.assertNotIn("Feel free to browse around", text)
        self.assertNotIn("Rawr.", text)


class TestBootcProgressRetranslate(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        mod = _load_progress_module("_progress_retranslate_test")
        cls.mod = mod
        cls.BootcProgress = mod.BootcProgress

    def _make_view(self, recipe=None):
        view = self.BootcProgress.__new__(self.BootcProgress)
        view._BootcProgress__window = types.SimpleNamespace(recipe=recipe or {})
        view._BootcProgress__running = False
        view.lbl_store = MagicMock()
        view.copy_log_button = MagicMock()
        view.console_button = MagicMock()
        view.media_button = MagicMock()
        view.btn_cancel = MagicMock()
        view.progressbar_text = MagicMock()
        view.progress_elapsed = MagicMock()
        view.fallback_dino = MagicMock()
        view.fallback_store_qr = MagicMock()
        return view

    def test_retranslate_preserves_branded_store_label_and_completed_progress_text(self):
        view = self._make_view(
            recipe={
                "branding": {"copy": {"store_label": "Shop Bluefin"}},
                "store_url": "https://example.com/store",
                "store_qr_resource": "/org/bootcinstaller/Installer/qr.svg",
            }
        )
        view._BootcProgress__setup_fallback_panel()
        view.lbl_store.set_label.assert_called_once_with("Shop Bluefin")
        view.lbl_store.set_label.reset_mock()

        view._has_started = True
        view.retranslate()

        view.lbl_store.set_label.assert_not_called()
        view.progressbar_text.set_label.assert_not_called()
        view.progress_elapsed.set_label.assert_not_called()
        view.btn_cancel.set_label.assert_called_once_with("Cancel")

    def test_retranslate_before_start_updates_unbranded_defaults(self):
        view = self._make_view()
        view.retranslate()

        view.lbl_store.set_label.assert_called_once_with("Visit the store")
        view.progressbar_text.set_label.assert_called_once_with("Installing")
        view.progress_elapsed.set_label.assert_called_once_with("0:00 elapsed")
