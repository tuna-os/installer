"""GTK-free fisherman process-lifecycle adapter.

Owns everything about running the privileged fisherman helper that is not
GTK: staging (delegated to fisherman_runner), argv construction (ditto),
launching and polling the subprocess, handing it the recipe on stdin, and
reading its output from the stdout pipe. No recipe file is written: fisherman
reads the recipe from stdin (`fisherman -`, tuna-os/fisherman#276), so the
passphrase and the user password never touch the disk.

fisherman's output comes back over a pipe, as in the other four frontends
(#429). Each line goes through bootc_shared.redact.LogRedactor before it is
written to the log file, so the TPM recovery key never reaches the disk. The
progress page gets the line as fisherman wrote it: it reads the key from the
`recovery_key` event for the recovery-key page.

`bootc_installer.views.progress.BootcProgress` is the GTK consumer: it owns
the widget state (progress bar, video, console) and the GLib timers that
call into this adapter, but it does not itself touch os.unlink, subprocess,
or file descriptors for the fisherman transport. That split is what makes
this module importable, and testable, without a display.

apply_progress_event() in bootc_shared.progress remains the protocol-translation
boundary; this module only decides *when* to hand it a line, not how to
interpret one.
"""

import json
import logging
import os
import queue
import signal
import subprocess
import threading
import time

from bootc_installer.utils import fisherman_runner

logger = logging.getLogger("Installer::FishermanSession")


# The recovery key does not stay in a log (#316, #337). The redaction is in
# bootc_shared.redact, which XFCE also uses; the names stay importable from
# here for the progress page and the log dialog.
from bootc_shared.redact import (  # noqa: E402,F401
    REDACTED,
    LogRedactor,
    read_log_redacted,
    redact_recovery_key,
    scrub_log_file,
)

# shared/progress/README.md, "Install log": the log keeps every run, and
# each run starts with one line that starts with this.
RUN_HEADER = "=== install started"

# The logs in which the last run of this process has no header, because the
# log could not be opened or the install did not start. The last section of
# such a file is an earlier run's.
_WITHOUT_CURRENT_RUN = set()


def _current_run_start(data) -> int:
    """Where the last run starts in `data` (str or bytes); 0 with no header."""
    marker = "\n" + RUN_HEADER
    if isinstance(data, bytes):
        marker = marker.encode()
    return data.rfind(marker) + 1


def current_run(text: str) -> str:
    """The part of an install log that the last run wrote: from its header
    line, or all of `text` when there is no header."""
    return text[_current_run_start(text):]


def collect_recovery_keys(text: str, known_key: str = "") -> tuple[str, ...]:
    """Return distinct recovery keys from `known_key` and `recovery_key` events in `text`."""
    keys = []
    if isinstance(known_key, str):
        stripped = known_key.strip()
        if stripped and stripped != REDACTED:
            keys.append(stripped)
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if '"recovery_key"' not in line or not line.startswith("{"):
            continue
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if isinstance(event, dict) and event.get("type") == "recovery_key":
            key = event.get("key")
            if isinstance(key, str):
                stripped = key.strip()
                if stripped and stripped != REDACTED and stripped not in keys:
                    keys.append(stripped)
    return tuple(keys)


def redact_with_keys(text: str, keys: tuple[str, ...] = ()) -> str:
    """Redact all `recovery_key` forms and every key in `keys` from `text`."""
    if not keys:
        return redact_recovery_key(text)
    for key in keys:
        text = redact_recovery_key(text, key)
    return text


def read_current_run(path: str, known_key: str = ""):
    """The current run's part of the log at `path`, without the recovery
    key. None when the log cannot be read or the run has none."""
    if path in _WITHOUT_CURRENT_RUN:
        return None
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            run_text = current_run(fh.read())
    except OSError:
        return None
    return redact_with_keys(run_text, collect_recovery_keys(run_text, known_key))


def scrub_current_run(path: str, known_key: str = "") -> bool:
    """Remove the recovery key from the current run's part of the log. True
    when that part holds none (also when there is no file).

    The bytes of earlier runs do not change, and the log is never removed:
    when the rewrite fails, that is logged and the result is False.
    """
    if path in _WITHOUT_CURRENT_RUN:
        return True
    try:
        fd = os.open(path, os.O_RDWR | os.O_NOFOLLOW)
        with os.fdopen(fd, "r+b") as log:
            data = log.read()
            start = _current_run_start(data)
            # surrogateescape: a byte that is not UTF-8 stays as it is.
            text = data[start:].decode("utf-8", "surrogateescape")
            clean = redact_recovery_key(text, known_key)
            if clean != text:
                log.seek(start)
                log.write(clean.encode("utf-8", "surrogateescape"))
                log.truncate()
                logger.info("Removed the recovery key from %s", path)
        return True
    except FileNotFoundError:
        return True
    except OSError as e:
        logger.error("Could not remove the recovery key from %s: %s", path, e)
        return False


class FishermanSession:
    """Runs one fisherman install, from launch to log drain to cleanup.

    Callers (a GTK widget, a headless test, an alternative frontend) drive
    this with their own scheduling — poll_process() and read_new_lines() are
    meant to be called from a timer, but this class does not start one.
    """

    def __init__(
        self,
        recipe: dict,
        *,
        in_flatpak: bool = fisherman_runner.IN_FLATPAK,
        use_sudo: bool = False,
        stage_base: str = fisherman_runner.STAGE_BASE,
        cache_dir: str = fisherman_runner.CACHE_DIR,
        host_path: str = fisherman_runner.HOST_PATH,
        log_path: str = fisherman_runner.LOG_PATH,
        popen=None,
    ):
        self._recipe = recipe
        self._in_flatpak = in_flatpak
        self._use_sudo = use_sudo
        self._stage_base = stage_base
        self._cache_dir = cache_dir
        self._host_path = host_path
        self.log_path = log_path
        # Injectable for tests; defaults to the real subprocess.Popen.
        if popen is None:
            popen = subprocess.Popen
        self._popen = popen

        self.proc = None
        # fisherman's output, line by line, as the reader thread took it
        # from the pipe; read_new_lines() hands it to the caller.
        self._lines = queue.Queue()
        self._reader = None

    def stage(self) -> bool:
        """Copy fisherman to a host-visible location, if running in Flatpak."""
        return fisherman_runner.stage_on_host(
            in_flatpak=self._in_flatpak,
            stage_base=self._stage_base,
            cache_dir=self._cache_dir,
            host_path=self._host_path,
        )

    def _remove_legacy_log(self):
        """Remove the log of an older version, which could write a recovery
        key to it. install.log is never removed."""
        path = os.path.join(self._cache_dir, "fisherman-output.log")
        try:
            os.unlink(path)
            logger.info("Deleted the log of an older version: %s", path)
        except FileNotFoundError:
            pass
        except OSError as e:
            logger.error("Could not delete the log of an older version: %s", e)

    def _open_log(self):
        """Open the log for appending and write this run's header line; None
        when that fails (the install still runs, with no log).

        The log carries fisherman's output with the recovery key redacted,
        and the user attaches it to bug reports: it is still nobody else's
        to read. O_NOFOLLOW refuses a symlink planted at the path; fchmod
        covers a file that something else created. O_RDWR is for the look at
        the last byte: a run that was cut off can end without a newline.
        """
        flags = os.O_RDWR | os.O_APPEND | os.O_CREAT | os.O_NOFOLLOW
        try:
            os.makedirs(os.path.dirname(self.log_path), mode=0o700, exist_ok=True)
            fd = os.open(self.log_path, flags, 0o600)
        except OSError as e:
            logger.error("Could not open the install log %s: %s", self.log_path, e)
            return None
        try:
            os.fchmod(fd, 0o600)
            size = os.fstat(fd).st_size
            torn = size > 0 and os.pread(fd, 1, size - 1) != b"\n"
            header = time.strftime(f"{RUN_HEADER}: fisherman, %Y-%m-%dT%H:%M:%S%z ===\n")
            os.write(fd, (("\n" if torn else "") + header).encode("utf-8"))
            log = os.fdopen(fd, "a", encoding="utf-8")
        except OSError as e:
            logger.error("Could not write to the install log %s: %s", self.log_path, e)
            os.close(fd)
            return None
        _WITHOUT_CURRENT_RUN.discard(self.log_path)
        return log

    def launch(self):
        """Stage fisherman if needed, then start it. Returns argv used, or None on staging failure."""
        _WITHOUT_CURRENT_RUN.add(self.log_path)  # until _open_log() has the header
        if not self.stage():
            return None
        self._remove_legacy_log()
        log = self._open_log()
        # No log_path: the wrapper does no redirection, and fisherman's
        # stdout and stderr come back on the pipe below.
        argv = fisherman_runner.build_argv(
            in_flatpak=self._in_flatpak,
            use_sudo=self._use_sudo,
            host_path=self._host_path,
            log_path=None,
        )
        logger.info("Launching fisherman: %s", argv)
        # stdin, stdout and stderr are pipes. flatpak-spawn forwards its fds
        # to the host bash, as for XFCE, and bash, pkexec and sudo hand them
        # on to fisherman. stdin carries the recipe, and fisherman reads it
        # to EOF. stderr joins stdout, so the lines keep their order.
        #
        # start_new_session: the wrapper (bash, or flatpak-spawn) leads its
        # own process group, which terminate() signals. Without it the
        # wrapper shared the GUI's group, and terminate()'s
        # killpg(getpgid(wrapper)) sent SIGTERM to the installer itself.
        # fisherman runs as root under pkexec, so the wrapper is all this
        # process can signal; fisherman cancels when its parent dies.
        try:
            self.proc = self._popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                    stderr=subprocess.STDOUT, start_new_session=True)
        except BaseException:
            if log is not None:
                log.close()
            raise
        logger.info("Fisherman PID: %s", self.proc.pid)
        self._reader = threading.Thread(
            target=self._read_output, args=(getattr(self.proc, "stdout", None), log),
            name="fisherman-output", daemon=True)
        self._reader.start()
        self._write_recipe()
        return argv

    def _read_output(self, stream, log):
        """The reader thread: each line of fisherman's output goes to the log
        without the recovery key, and to the caller as fisherman wrote it.

        Runs until fisherman closes its stdout. The log file is this
        thread's alone, and it closes it.
        """
        redactor = LogRedactor()
        try:
            for raw in stream if stream is not None else ():
                if isinstance(raw, bytes):
                    raw = raw.decode("utf-8", errors="replace")
                line = raw.rstrip("\n")
                if log is not None:
                    try:
                        log.write(redactor.line(line) + "\n")
                        log.flush()
                    except (OSError, ValueError) as e:
                        logger.error("Could not write to %s: %s", self.log_path, e)
                        log = None
                self._lines.put(line)
        except (OSError, ValueError) as e:
            logger.error("Could not read fisherman's output: %s", e)
        finally:
            if log is not None:
                try:
                    log.close()
                except OSError:
                    pass

    def _write_recipe(self):
        """Write the recipe to fisherman's stdin and close it.

        A recipe is a few KiB, well under a pipe's buffer, so the write does
        not wait for fisherman (or the polkit prompt in front of it) to read.
        If the wrapper is already gone, fisherman never ran and its exit code
        says why; nothing is written anywhere else.
        """
        stdin = getattr(self.proc, "stdin", None)
        if stdin is None:
            return
        try:
            stdin.write(json.dumps(self._recipe).encode("utf-8"))
        except (BrokenPipeError, OSError) as e:
            logger.error("Could not hand the recipe to fisherman: %s", e)
        finally:
            try:
                stdin.close()
            except OSError:
                pass
            # The recipe holds the LUKS passphrase and the account password.
            # fisherman has it now; this process has no more use for it.
            self._recipe = None

    def poll_process(self):
        """Return the exit code if fisherman has finished, else None."""
        if self.proc is None:
            return None
        return self.proc.poll()

    def open_log_for_tailing(self) -> bool:
        """Whether there is output to read: True once launch() has started
        fisherman. The name is the one the progress page has always called."""
        return self._reader is not None

    def _take_lines(self) -> list[str]:
        lines = []
        while True:
            try:
                lines.append(self._lines.get_nowait())
            except queue.Empty:
                return lines

    def read_new_lines(self) -> list[str]:
        """The complete lines fisherman has written since the last call, as
        it wrote them (the recovery key included: the page needs it).
        [] before launch() or when there is nothing new."""
        return self._take_lines()

    # How long drain_remaining() waits for fisherman's stdout to close.
    DRAIN_TIMEOUT = 5.0

    def drain_remaining(self) -> list[str]:
        """The lines left after fisherman exits, the last unterminated one
        included; blank lines are dropped.

        Call once after poll_process() reports the process has exited: the
        exit can come before the reader thread has taken the last lines.
        The wait is bounded, so a child of fisherman that keeps the pipe
        open does not hold up the done page.
        """
        if self._reader is not None:
            self._reader.join(timeout=self.DRAIN_TIMEOUT)
            if self._reader.is_alive():
                logger.warning("fisherman's output is still open %.0fs after it exited",
                               self.DRAIN_TIMEOUT)
        return [line for line in self._take_lines() if line.strip()]

    def scrub_log(self, known_key: str = "") -> bool:
        """Remove the recovery key from this run's part of the log. The
        session writes the log redacted; this is for a line that had the key
        before the `recovery_key` event named it."""
        return scrub_current_run(self.log_path, known_key)

    # How long terminate() waits for the wrapper to exit after SIGTERM.
    TERMINATE_TIMEOUT = 5.0

    def request_cancel(self) -> bool:
        """Ask the install to stop and return at once: SIGTERM the wrapper's
        group, as terminate() does, without the wait. The caller keeps its
        poll_process() timer, which sees the wrapper's exit. True when a
        signal was sent."""
        if self.proc is None or self.proc.poll() is not None:
            return False
        logger.warning("Cancelling fisherman (PID %s) on the user's request", self.proc.pid)
        try:
            os.killpg(self.proc.pid, signal.SIGTERM)
        except (OSError, ProcessLookupError):
            try:
                self.proc.terminate()
            except OSError as e:
                logger.debug("Could not terminate fisherman process: %s", e)
                return False
        return True

    def terminate(self):
        """Cancel the install (e.g. window closed): SIGTERM the wrapper's group.

        launch() starts the wrapper as the leader of its own process group,
        so the group id is its pid. That is signalled directly rather than
        through os.getpgid(): if the wrapper were ever in this process's
        group, getpgid() would name the installer's own group (which is what
        used to happen), while killpg(pid) fails with ESRCH and falls back
        to signalling the wrapper alone.

        fisherman runs as root via pkexec, so it cannot be signalled from
        here; it notices its parent's death and runs its cleanup handler
        (unmount, close LUKS), exiting 130. The wrapper is then reaped with
        a bounded wait so its exit status is collected, not left a zombie.
        """
        if self.proc is None:
            return
        if self.proc.poll() is not None:
            return
        logger.warning("Terminating fisherman (PID %s) due to window close", self.proc.pid)
        try:
            os.killpg(self.proc.pid, signal.SIGTERM)
        except (OSError, ProcessLookupError):
            try:
                self.proc.terminate()
            except OSError as e:
                logger.debug("Could not terminate fisherman process: %s", e)
        try:
            code = self.proc.wait(timeout=self.TERMINATE_TIMEOUT)
            logger.info("fisherman wrapper exited with %s after SIGTERM", code)
        except subprocess.TimeoutExpired:
            logger.warning("fisherman wrapper (PID %s) still running %.0fs after SIGTERM",
                           self.proc.pid, self.TERMINATE_TIMEOUT)
