#!/usr/bin/env python3
"""Page by page: the Niri wizard against the mock fishermand.

The real ui/installer.qml runs under PyQt6 offscreen with tests/qml-stubs.
Each command the QML starts is taken from the stub Process and run on the
REAL backend binary (installer/), which talks Varlink to a mock
`fishermand`; its real stdout, stderr and exit code go back into the QML.
The pages are driven with clicks and the Return key.

The `happy` mock is the one that already runs (TUNA_FISHERMAN_SOCKET). The
other scenarios are started here from FISHERMAND_BIN. A missing backend,
socket or binary is a failure, never a skip, and so is a run that did not
take the daemon path.

The `non-latin` walk picks a Russian layout and locale, and goes back to a
Latin layout to type the username (a second `happy` mock).

Fixtures, for what the mock cannot supply or what must not touch this
computer:
  netcheck          the network (online, or offline to hold the Source step)
  session-get       the live session's keyboard, language and time zone
  session-set, readiness, network-settings, reboot, poweroff, firmware
                    recorded and answered with success, never run
  catalog file      shared/e2e/catalog.json (FISHERMAN_IMAGES_PATH)
  branding          tests/e2e/branding.json
  os-release        RELEASE_TYPE, for the prerelease page
  EULA file         for the eula page and its unreadable state

Pages of installer.qml that are not walked: none (NOT_WALKED). The welcome
page is walked as try-or-install only, because the mock always reports live
media. The legacy `fisherman -` path (source check, plan) is not this test's.

    cd installer && go build -o tuna-installer-niri . && cd ..
    fishermand --mock --scenario happy --socket-dir /tmp/fsock &
    TUNA_FISHERMAN_SOCKET=/tmp/fsock/io.tunaos.Fisherman \\
    FISHERMAND_BIN=$(command -v fishermand) python3 tests/e2e/pages_mock.py
"""
import json
import os
import queue
import re
import stat
import subprocess
import sys
import tempfile
import threading
import time

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BACKEND = os.environ.get("TUNA_BACKEND", os.path.join(REPO, "installer", "tuna-installer-niri"))
SOCKET = os.environ.get("TUNA_FISHERMAN_SOCKET", "")
FISHERMAND = os.environ.get("FISHERMAND_BIN", "")

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
os.environ.setdefault("QT_QUICK_BACKEND", "software")
os.environ["QML2_IMPORT_PATH"] = os.path.join(REPO, "tests", "qml-stubs")
os.environ["QML_IMPORT_PATH"] = os.environ["QML2_IMPORT_PATH"]

from PyQt6.QtCore import (Q_ARG, QEventLoop, QMetaObject, QObject, QPoint,  # noqa: E402
                          QPointF, Qt, QTimer, QUrl, QVariant)
from PyQt6.QtGui import QGuiApplication  # noqa: E402
from PyQt6.QtQml import QQmlApplicationEngine  # noqa: E402
from PyQt6.QtQuick import QQuickWindow  # noqa: E402
from PyQt6.QtTest import QTest  # noqa: E402
from PyQt6 import sip  # noqa: E402

(WELCOME, SESSION, SOURCE, DISK, ENCRYPTION, ACCOUNT, CONFIRM, PROGRESS, DONE,
 RST, WIPE, PRERELEASE, EULA, RECOVERY, HANDOFF) = range(15)
NOT_WALKED = {}  # page index -> why

# Run on the real backend; everything else is a fixture or a failure.
REAL = {"detect", "discover-disks", "catalog", "eula", "validate",
        "configure-target", "install", "recovery-key", "handoff", "cancel"}
RECORDED = {"session-set", "readiness", "network-settings", "reboot",
            "poweroff", "firmware"}
SESSION_STATE = {
    "keyboard": {"current": "us", "available": ["us", "de", "ru"],
                 "names": {"us": "English (US)", "de": "German", "ru": "Russian"}},
    "locale": {"current": "en_US.UTF-8",
               "available": ["en_US.UTF-8", "de_DE.UTF-8", "ru_RU.UTF-8"],
               "names": {"ru_RU.UTF-8": "Русский (RU)"}},
    "timezone": {"current": "UTC", "available": ["UTC", "Europe/Berlin"], "names": {}},
}
PASSPHRASE = "walk-passphrase-7"
PASSWORD = "walk-password-7"

WORK = tempfile.mkdtemp(prefix="niri-pages-")
visited = set()


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def settle(ms=50):
    loop = QEventLoop()
    QTimer.singleShot(ms, loop.quit)
    loop.exec()


def write(name, text):
    path = os.path.join(WORK, name)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text)
    return path


def plain(value):
    return value.toVariant() if hasattr(value, "toVariant") else value


class Wizard:
    """One run of installer.qml against one mock daemon."""

    def __init__(self, scenario, sock, prerelease=False, eula=None):
        self.scenario = scenario
        state = tempfile.mkdtemp(dir=WORK)
        self.env = {k: v for k, v in os.environ.items()
                    if k not in ("TUNA_INSTALLER_BACKEND", "BOOTC_INSTALLER_BACKEND",
                                 "TUNA_USE_FISHERMAND", "TUNA_CAPTURE_DIR",
                                 "TUNA_FISHERMAND_SOCKET", "BOOTC_INSTALLER_FAKE_PROBE")}
        release = "RELEASE_TYPE=pre-release\n" if prerelease else "ID=linux\n"
        self.env.update({
            "TUNA_FISHERMAN_SOCKET": sock,
            # No recipe CLI: a fall back to the legacy path cannot work.
            "BOOTC_FISHERMAN_PATH": os.path.join(WORK, "no-fisherman"),
            "BOOTC_INSTALLER_BRANDING": os.path.join(REPO, "tests", "e2e", "branding.json"),
            "FISHERMAN_IMAGES_PATH": os.path.normpath(os.path.join(
                REPO, "..", "..", "shared", "e2e", "catalog.json")),
            "TUNA_OS_RELEASE": write(f"os-release-{scenario}", release),
            "TUNA_EULA_FILE": eula or os.path.join(WORK, "no-eula"),
            "XDG_STATE_HOME": state, "XDG_RUNTIME_DIR": state, "XDG_CONFIG_HOME": state,
        })
        self.state = state
        self.online = True
        self.hold_session = False
        self.held_session = None
        self.install = None
        self.calls = []       # (subcommand, stdin)
        self.answers = {}     # subcommand -> last stdout
        self.quit = False

        self.engine = QQmlApplicationEngine()
        self.engine.quit.connect(lambda: setattr(self, "quit", True))
        self.engine.load(QUrl.fromLocalFile(os.path.join(REPO, "ui", "installer.qml")))
        check(self.engine.rootObjects(), "installer.qml did not load")
        self.root = sip.cast(self.engine.rootObjects()[0], QQuickWindow)
        settle(200)  # the stub's own answers to the two start-up commands
        self.procs = [p for p in self.root.findChildren(QObject)
                      if p.property("fixtures") is not None]
        self.serving = set()  # indices of procs whose run was taken
        startup = []
        for proc in self.procs:
            proc.setProperty("held", True)
            command = plain(proc.property("command"))
            if len(command) > 1 and command[1] in ("detect", "eula"):
                startup.append(proc)
        check(len(startup) == 2, "detect and eula processes not found")
        # Again, now on the real backend.
        for proc in startup:
            proc.setProperty("running", True)
        self.root.requestActivate()
        self.wait(lambda: "eula" in self.answers and "detect" in self.answers, "detect and eula")
        facts = json.loads(self.answers["detect"])
        check(facts.get("daemon") is True, f"{scenario}: detect did not take the daemon path")
        check(self.prop("daemonMode") is True, f"{scenario}: the QML is not in daemon mode")

    # -- the backend ---------------------------------------------------------

    def answer(self, proc, out="", err="", code=0):
        stderr = proc.property("stderr")
        if stderr is not None and err:
            # A StdioCollector takes the whole stream, a SplitParser each line.
            whole = stderr.property("text") is not None
            for line in ([err] if whole else err.splitlines()):
                QMetaObject.invokeMethod(stderr, "feed", Q_ARG(QVariant, line))
        command = plain(proc.property("command"))
        proc.setProperty("exitCode", code)
        proc.setProperty("fixtures", {command[1]: out})
        QMetaObject.invokeMethod(proc, "answer")

    def serve(self, proc):
        sub, *args = plain(proc.property("command"))[1:]
        stdin = proc.property("written") if proc.property("stdinEnabled") else ""
        self.calls.append((sub, stdin))
        if sub == "netcheck":
            return self.answer(proc, json.dumps({"connected": self.online}))
        if sub == "session-get":
            if self.hold_session:
                self.held_session = proc
                return None
            return self.answer(proc, json.dumps(SESSION_STATE))
        if sub in RECORDED:
            return self.answer(proc)
        check(sub in REAL, f"{self.scenario}: the QML ran `{sub}`, which the daemon path does not")
        argv = [BACKEND, sub, *args]
        if sub == "install":
            child = subprocess.Popen(argv, env=self.env, text=True, stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            child.stdin.write(stdin)
            child.stdin.close()
            lines = queue.Queue()
            reader = threading.Thread(
                target=lambda: [lines.put(x.rstrip("\n")) for x in child.stdout], daemon=True)
            reader.start()
            self.install = (proc, child, reader, lines, [])
            return None
        done = subprocess.run(argv, env=self.env, input=stdin or "", text=True,
                              capture_output=True, timeout=60, check=False)
        self.answers[sub] = done.stdout
        return self.answer(proc, done.stdout, done.stderr, done.returncode)

    def pump(self):
        settle(20)
        for index, proc in enumerate(self.procs):
            if not proc.property("running"):
                self.serving.discard(index)
            elif index not in self.serving:
                self.serving.add(index)
                self.serve(proc)
        if not self.install:
            return
        proc, child, reader, lines, seen = self.install
        finished = child.poll() is not None and not reader.is_alive()
        parser = proc.property("stdout")
        pending = []
        while not lines.empty():
            pending.append(lines.get())
        seen.extend(pending)
        for line in pending:
            QMetaObject.invokeMethod(parser, "feed", Q_ARG(QVariant, line))
        if finished:
            self.install = None
            self.answers["install"] = "\n".join(seen)
            # The stub feeds its payload once more: an empty line.
            self.answer(proc, code=child.returncode)

    def wait(self, condition, what, seconds=30):
        deadline = time.monotonic() + seconds
        while True:
            self.pump()
            if condition():
                return
            if time.monotonic() > deadline:
                fail(f"{self.scenario}: timed out waiting for {what} on page {self.page()}")

    def idle(self, ms=500):
        """Let debounce timers fire and their commands answer."""
        end = time.monotonic() + ms / 1000
        while time.monotonic() < end:
            self.pump()

    # -- the window ----------------------------------------------------------

    def prop(self, name):
        return plain(self.root.property(name))

    def page(self):
        return self.prop("currentPage")

    def on(self, page):
        self.wait(lambda: self.page() == page, f"page {page}")
        visited.add(page)
        self.idle(100)

    def items(self, item=None):
        item = item or self.root.contentItem()
        yield item
        for child in item.childItems():
            yield from self.items(child)

    def find(self, **wanted):
        """The one visible item with these properties."""
        def matches(item):
            if "name" in wanted and item.objectName() != wanted["name"]:
                return False
            # `text` alone also matches a button's own label: take the button.
            if "text" in wanted and item.property("tonal") is None:
                return False
            return all(item.property(k) == v for k, v in wanted.items() if k != "name")
        found = [i for i in self.items() if matches(i) and i.isVisible()]
        check(len(found) == 1, f"{self.scenario}: page {self.page()} has {len(found)} "
                               f"visible items matching {wanted}")
        return found[0]

    def shown(self, name):
        return any(i.objectName() == name and i.isVisible() for i in self.items())

    def click(self, **wanted):
        item = self.find(**wanted)
        check(item.isEnabled(), f"{self.scenario}: {wanted} is disabled on page {self.page()}")
        point = item.mapToScene(QPointF(item.width() / 2, item.height() / 2))
        QTest.mouseClick(self.root, Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier,
                         QPoint(round(point.x()), round(point.y())))
        self.idle(100)

    def key(self, modifier=Qt.KeyboardModifier.NoModifier):
        item = self.root.activeFocusItem()
        if item is not None:
            item.setProperty("focus", False)
        QTest.keyClick(self.root, Qt.Key.Key_Return, modifier)
        self.idle(100)

    def enter(self):
        self.key()

    def type(self, field, text):
        field.setProperty("text", text)
        QMetaObject.invokeMethod(field, "textEdited")

    def held(self, what, button=None):
        """Continue does not move on: the button is off and Return does nothing."""
        page = self.page()
        if button:
            check(not self.find(name=button).isEnabled(),
                  f"{self.scenario}: {button} is enabled with {what}")
        self.enter()
        check(self.page() == page,
              f"{self.scenario}: Return left page {page} for {self.page()} with {what}")

    def close(self):
        check(not self.install, f"{self.scenario}: an install is still running")
        self.engine.deleteLater()
        settle(100)

    # -- the steps -----------------------------------------------------------

    def welcome(self):
        self.on(WELCOME)
        self.click(name="installNowButton")

    def session(self):
        self.on(SESSION)
        self.wait(lambda: self.prop("sessionLoaded"), "session-get")
        self.enter()

    def source(self):
        self.on(SOURCE)
        self.wait(lambda: self.prop("catalogLoaded"), "the catalog")
        self.idle()
        self.enter()

    def to_disk(self):
        self.welcome()
        self.session()
        self.source()

    def disk(self):
        self.on(DISK)
        self.wait(lambda: self.prop("disksProbed"), "the disks")
        self.held("no disk chosen", "diskNextButton")
        self.click(primaryText="Mock NVMe 512")
        self.enter()

    def choose_passphrase(self):
        """The passphrase fields, after each way they can hold Continue."""
        first = self.find(name="passphraseField")
        second = self.find(placeholderText="Confirm passphrase")
        self.wait(lambda: self.prop("encryptionProblem") != "", "the daemon to refuse no passphrase")
        self.held("an empty passphrase")
        first.setProperty("text", PASSPHRASE)
        second.setProperty("text", PASSPHRASE + "x")
        self.wait(lambda: self.prop("encryptionProblem") == "", "the passphrase to validate")
        self.held("two different passphrases")
        second.setProperty("text", PASSPHRASE)

    def account(self):
        self.on(ACCOUNT)
        self.held("an empty account", "accountNextButton")
        user = self.find(name="accountUsername")
        password = self.find(name="accountPassword")
        again = self.find(name="accountPasswordConfirm")
        self.type(user, "Bad Name")
        self.type(password, PASSWORD)
        self.type(again, PASSWORD)
        self.wait(lambda: self.prop("usernameProblem") != "", "the daemon to refuse the username")
        self.held("a bad username", "accountNextButton")
        self.type(user, "walker")
        self.wait(lambda: self.prop("usernameProblem") == "", "the username to validate")
        self.type(again, PASSWORD + "x")
        self.held("two different passwords", "accountNextButton")
        self.type(again, PASSWORD)
        self.enter()

    def confirm(self):
        self.on(CONFIRM)
        # hostField has no objectName: the one text field with the hostname.
        host = next(i for i in self.items() if i.isVisible()
                    and i.property("isError") is not None
                    and i.property("text") == self.prop("hostname"))
        good = self.prop("hostname")
        self.type(host, "bad host!")
        self.wait(lambda: self.prop("hostnameProblem") != "", "the daemon to refuse the hostname")
        self.held("a bad hostname", "confirmInstallButton")
        self.type(host, good)
        self.wait(lambda: self.prop("canInstall"), "Install to be offered")
        self.enter()

    def installed(self):
        """The install ran to its end over the daemon's event stream."""
        self.wait(lambda: self.install is None and self.page() not in (CONFIRM, PROGRESS),
                  "the install to end")
        visited.add(PROGRESS)
        out = self.answers["install"]
        check(self.prop("installSuccess"), f"{self.scenario}: the install failed:\n{out}")
        for kind in ('"type":"step"', '"type":"complete"'):
            check(kind in out, f"{self.scenario}: no {kind} event from the daemon:\n{out}")
        check(self.prop("installStep") > 0 and self.prop("installFraction") == 1.0,
              f"{self.scenario}: the bar ended at {self.prop('installFraction')}")
        self.daemon_log("complete")

    def daemon_log(self, outcome):
        text = ""
        for base, _, files in os.walk(self.state):
            for name in files:
                with open(os.path.join(base, name), encoding="utf-8", errors="replace") as fh:
                    text += fh.read()
        check(f"=== fishermand install: {outcome} ===" in text,
              f"{self.scenario}: install.log does not show a daemon install that ended {outcome}")

    def recovery(self):
        self.on(RECOVERY)
        check(self.prop("recoveryKeyError") == "",
              f"{self.scenario}: the recovery key failed: {self.prop('recoveryKeyError')}")
        check(re.fullmatch(r"[cbdefghijklnrtuv]{8}(-[cbdefghijklnrtuv]{8}){7}",
                           self.prop("recoveryKey")), "the recovery key is not the daemon's shape")
        self.held("an unacknowledged key", "recoveryContinueButton")
        self.click(name="recoveryQrButton")
        check(self.shown("recoveryQrDoneButton"), "the QR dialog did not open")
        self.click(name="recoveryQrDoneButton")
        self.click(name="recoveryAckButton")
        self.enter()

    def handoff(self):
        self.on(HANDOFF)
        self.wait(lambda: "handoff" in self.answers and self.prop("handoffStarted"),
                  "handoff")
        self.idle()
        check(self.prop("handoffError") == "",
              f"{self.scenario}: handoff failed: {self.prop('handoffError')}")

    def done(self, title):
        self.on(DONE)
        shown = self.find(name="doneTitle").property("text")
        check(title in shown, f"{self.scenario}: the done page reads {shown!r}, not {title!r}")

    def finish_with_reboot(self):
        self.handoff()
        self.held("nothing to continue into")
        check(not self.shown("handoffContinueButton"), "Continue on a handoff that needs a restart")
        self.click(name="handoffNotNowButton")
        self.done("is installed")
        self.click(name="doneRestartButton")
        check("reboot" in [c for c, _ in self.calls], "Restart ran no reboot")


# -- the scenarios ------------------------------------------------------------

def happy(sock):
    """Every page of the install flow, with what holds each one."""
    w = Wizard("happy", sock, prerelease=True,
               eula=write("eula.xml", "<component><agreement type='eula'><agreement_section>"
                                      "<description><p>Walk terms.</p></description>"
                                      "</agreement_section></agreement></component>"))
    w.on(WELCOME)
    w.hold_session = True
    w.enter()

    w.on(SESSION)
    w.wait(lambda: w.held_session is not None, "session-get")
    w.held("the session not read", "sessionNextButton")
    w.hold_session = False
    w.answer(w.held_session, json.dumps(SESSION_STATE))
    w.wait(lambda: w.prop("sessionCanContinue"), "the session values")
    w.find(name="sessionKeyboard").setProperty("editText", "German")
    w.click(name="privacyLocationRow")
    w.enter()

    w.on(SOURCE)
    check(("session-set", '{"keyboard":"de"}') in w.calls, f"session-set not asked: {w.calls}")
    check(json.loads(w.answers["configure-target"])["configured"] is True,
          "the daemon did not store the session's picks")
    w.wait(lambda: w.prop("catalogLoaded"), "the catalog")
    w.online = False
    w.click(primaryText=w.prop("catalogLeaves")[-1]["breadcrumb"])
    w.wait(lambda: w.prop("downloadBlocked") and w.prop("netChecked"), "the offline check")
    w.held("an image to download and no network", "sourceNextButton")
    w.online = True
    QMetaObject.invokeMethod(w.root, "recheckNetwork")
    w.wait(lambda: not w.prop("downloadBlocked"), "the network")
    w.click(primaryText="Install " + w.prop("productName"))
    w.enter()

    w.on(PRERELEASE)
    w.enter()

    w.on(EULA)
    check("Walk terms." in w.find(name="eulaText").property("text"), "the terms are not shown")
    w.held("the terms not accepted", "eulaContinueButton")
    w.click(name="eulaAckButton")
    w.enter()

    w.disk()

    w.on(ENCRYPTION)
    check(w.prop("encType") == "tpm2-luks", f"the default is {w.prop('encType')}")
    # A passphrase typed, then given up for the TPM: it must not be used.
    w.click(primaryText="Passphrase")
    w.choose_passphrase()
    w.click(primaryText="TPM")
    w.enter()

    w.account()
    w.confirm()
    w.installed()
    w.recovery()
    w.finish_with_reboot()
    w.close()


def no_tpm(sock):
    w = Wizard("no-tpm", sock)
    w.to_disk()
    w.disk()
    w.on(ENCRYPTION)
    offered = w.prop("offeredEncryptionTypes")
    check(offered == ["luks-passphrase"], f"without a TPM the choices are {offered}")
    w.choose_passphrase()
    w.enter()
    w.account()
    w.confirm()
    w.installed()
    w.recovery()
    w.finish_with_reboot()
    w.close()


def gates(scenario, sock):
    w = Wizard(scenario, sock)
    w.on(WELCOME)
    w.wait(lambda: w.prop("gateOpen"), "the requirements dialog")
    w.held("an unmet requirement")
    if scenario == "no-uefi":
        check(not any(i.isVisible() and i.property("text") == "Continue anyway"
                      for i in w.items()), "a BIOS boot offers Continue anyway")
        w.click(text="Firmware setup")
        check("firmware" in [c for c, _ in w.calls], "Firmware setup ran nothing")
    else:
        w.click(text="Continue anyway")
        w.enter()
        w.on(SESSION)
    w.close()


def rst(sock):
    directory = os.path.join(WORK, "unreadable-eula")
    os.makedirs(directory, exist_ok=True)
    w = Wizard("rst", sock, eula=directory)
    w.to_disk()
    w.on(EULA)
    w.held("unreadable terms")
    check(not w.shown("eulaContinueButton"), "Continue on unreadable terms")
    w.close()

    w = Wizard("rst", sock)
    w.to_disk()
    w.on(RST)
    w.enter()
    w.on(DISK)
    w.wait(lambda: w.prop("disksProbed"), "the disks")
    check([d["path"] for d in w.prop("disks")] == ["/dev/sdb"], f"RST lists {w.prop('disks')}")
    w.held("only a disk that is too small", "diskNextButton")
    w.key(Qt.KeyboardModifier.ShiftModifier)
    w.on(RST)
    w.close()


def wipe(scenario, sock):
    w = Wizard(scenario, sock)
    w.to_disk()
    w.disk()
    w.on(WIPE)
    if scenario == "tight-space":
        check(w.prop("installMode") == "erase", "a full disk does not default to erase")
        check(not w.find(name="wipeFreeRow").isEnabled(), "free space offered on a full disk")
        check(w.prop("wipeCountdown") > 0, "no countdown")
        w.held("the countdown running", "wipeContinueButton")
        w.wait(lambda: w.prop("wipeCountdown") == 0, "the countdown", 10)
        mode = "erase"
    else:
        check(w.prop("installMode") == "free_space", "free space is not the default")
        mode = "free_space"
    w.enter()
    w.on(ENCRYPTION)
    w.enter()
    w.account()
    w.confirm()
    w.installed()
    sent = next(json.loads(s) for c, s in w.calls if c == "install")
    check(sent["installMode"] == mode, f"the install got {sent['installMode']}, not {mode}")
    w.close()


def to_install(scenario, sock):
    w = Wizard(scenario, sock)
    w.to_disk()
    w.disk()
    w.on(ENCRYPTION)
    w.enter()
    w.account()
    w.confirm()
    return w


def failed(scenario, sock):
    w = to_install(scenario, sock)
    w.done("Installation failed")
    visited.add(PROGRESS)
    out = w.answers["install"]
    check('"type":"error"' in out and w.prop("installError"),
          f"{scenario}: no error event from the daemon:\n{out}")
    check(not w.shown("doneRestartButton"), "Restart offered after a failed install")
    w.daemon_log("failed")
    w.close()


def cancel(sock):
    w = to_install("cancel", sock)
    w.on(PROGRESS)
    w.wait(lambda: w.prop("installStep") > 0, "the first step")
    w.click(name="cancelInstallButton")
    w.click(name="cancelKeepButton")
    check(w.page() == PROGRESS and w.install, "Keep installing stopped the install")
    w.click(name="cancelInstallButton")
    w.click(name="cancelConfirmButton")
    w.done("Installation cancelled")
    w.daemon_log("cancelled")
    w.close()


def handoff_mode(scenario, sock):
    w = to_install(scenario, sock)
    w.installed()
    w.recovery()
    if scenario == "handoff-migrate":
        w.handoff()
        check(w.shown("handoffContinueButton"), "no Continue into the migrated session")
        w.enter()
        check(w.quit, "Return did not leave the installer")
    else:
        w.handoff()
        body = w.find(name="handoffBody").property("text")
        check("installed copy" in body, f"soft reboot reads {body!r}")
        w.click(name="handoffRebootButton")
        check("reboot" in [c for c, _ in w.calls], "Restart ran no reboot")
    w.close()


def non_latin(sock):
    """A layout with no Latin letters, and the way back to type a username."""
    w = Wizard("non-latin", sock)

    def sent(command):
        return [json.loads(s) for c, s in w.calls if c == command]

    def choose(keyboard, language=None):
        """The Session step, from there to the Source step."""
        w.on(SESSION)
        w.wait(lambda: w.prop("sessionCanContinue"), "the session values")
        w.find(name="sessionKeyboard").setProperty("editText", keyboard)
        if language:
            w.find(name="sessionLocale").setProperty("editText", language)
        w.enter()
        w.on(SOURCE)

    def to_account():
        w.source()
        if w.calls.count(("session-set", json.dumps({"keyboard": "us"}, separators=(",", ":")))):
            w.on(DISK)  # the disk chosen on the first pass is kept
            w.enter()
        else:
            w.disk()
        w.on(ENCRYPTION)
        w.enter()
        w.on(ACCOUNT)

    def back_to_session():
        # With the mouse: the layout does not matter for a click.
        for page in (ENCRYPTION, DISK, SOURCE, SESSION):
            w.click(text="Back")
            w.on(page)

    w.welcome()
    choose("Russian", "Русский (RU)")
    check(sent("session-set") == [{"keyboard": "ru", "locale": "ru_RU.UTF-8"}],
          f"session-set got {sent('session-set')}")
    target = sent("configure-target")[-1]
    check((target["keymap"], target["locale"]) == ("ru", "ru_RU.UTF-8"),
          f"ConfigureTarget got {target}")
    check(json.loads(w.answers["configure-target"])["configured"] is True,
          "the daemon did not store the Russian picks")
    to_account()

    # What a Russian layout types is not a username.
    w.type(w.find(name="accountUsername"), "гость")
    w.wait(lambda: w.prop("usernameProblem") != "", "the daemon to refuse a Cyrillic username")
    w.held("a Cyrillic username", "accountNextButton")

    back_to_session()
    shown = w.find(name="sessionKeyboard").property("editText")
    check(shown == "Russian", f"the Session step shows {shown!r} after Back")
    choose("English (US)")
    check(sent("session-set")[-1] == {"keyboard": "us"},
          f"the Latin layout was not restored: {sent('session-set')}")
    to_account()
    w.type(w.find(name="accountUsername"), "walker")
    w.type(w.find(name="accountPassword"), PASSWORD)
    w.type(w.find(name="accountPasswordConfirm"), PASSWORD)
    w.wait(lambda: w.prop("usernameProblem") == "", "the username to validate")

    # And the Russian layout again: the username stays.
    back_to_session()
    choose("Russian")
    check(sent("session-set")[-1] == {"keyboard": "ru"}, f"session-set got {sent('session-set')}")
    to_account()
    w.enter()

    w.on(CONFIRM)
    for name, expected in (("confirmKeyboard", "Russian"), ("confirmLocale", "Русский (RU)"),
                           ("confirmUsername", "walker")):
        shown = w.find(name=name).property("text")
        check(shown == expected, f"{name} reads {shown!r}, not {expected!r}")
    target = [t for t in sent("configure-target") if "keymap" in t][-1]
    check((target["keymap"], target["locale"]) == ("ru", "ru_RU.UTF-8"),
          f"ConfigureTarget got {target}")
    w.close()


SCENARIOS = {
    "happy": happy,
    "non-latin": non_latin,
    "no-tpm": no_tpm,
    "low-ram": lambda s: gates("low-ram", s),
    "no-uefi": lambda s: gates("no-uefi", s),
    "rst": rst,
    "existing-data": lambda s: wipe("existing-data", s),
    "tight-space": lambda s: wipe("tight-space", s),
    "device-lost": lambda s: failed("device-lost", s),
    "repart-error": lambda s: failed("repart-error", s),
    "cancel": cancel,
    "handoff-migrate": lambda s: handoff_mode("handoff-migrate", s),
    "handoff-soft-reboot": lambda s: handoff_mode("handoff-soft-reboot", s),
}


def start_mock(scenario):
    directory = tempfile.mkdtemp(dir=WORK)
    daemon = subprocess.Popen([FISHERMAND, "--mock", "--scenario", scenario,
                               "--socket-dir", directory, "--step-delay", "5ms"])
    sock = os.path.join(directory, "io.tunaos.Fisherman")
    deadline = time.monotonic() + 10
    while not os.path.exists(sock):
        check(time.monotonic() < deadline and daemon.poll() is None,
              f"the {scenario} mock did not open its socket")
        time.sleep(0.05)
    return daemon, sock


def main():
    check(os.access(BACKEND, os.X_OK), f"backend binary not built at {BACKEND}")
    check(os.access(FISHERMAND, os.X_OK), "FISHERMAND_BIN is not the mock fishermand")
    check(os.path.exists(SOCKET) and stat.S_ISSOCK(os.stat(SOCKET).st_mode),
          f"TUNA_FISHERMAN_SOCKET is not a socket: {SOCKET!r}")
    _app = QGuiApplication(sys.argv)  # must outlive the engines
    for scenario, walk in SCENARIOS.items():
        print(f"[pages] {scenario}", flush=True)
        if scenario == "happy":
            walk(SOCKET)
            continue
        # non-latin is a walk of its own on a second `happy` mock.
        daemon, sock = start_mock("happy" if scenario == "non-latin" else scenario)
        try:
            walk(sock)
        finally:
            daemon.kill()
            daemon.wait()

    probe = Wizard("coverage", SOCKET)
    pages = set(range(len(probe.prop("pageNames"))))
    probe.close()
    missing = pages - visited - set(NOT_WALKED)
    check(not missing, f"pages neither walked nor listed in NOT_WALKED: {sorted(missing)}")
    print(f"OK: walked {len(visited)} of {len(pages)} pages over the daemon")


if __name__ == "__main__":
    main()
