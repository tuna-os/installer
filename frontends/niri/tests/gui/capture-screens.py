#!/usr/bin/env python3
"""Render every wizard page of ui/installer.qml to PNG, plus an animated
walkthrough, for docs/gui-walkthrough.md and the README.

The installer normally runs under Quickshell on a Wayland compositor, which is
why it has been effectively impossible to look at. This loads the SAME,
UNMODIFIED installer.qml under a plain Qt Quick runtime by supplying local stub
implementations of the two Quickshell modules it imports (tests/qml-stubs).

Nothing is spawned: the stubbed Process serves canned backend output. That is a
safety property, not a convenience — the real backend runs fisherman, which
partitions a disk.

    QT_QPA_PLATFORM=offscreen python3 tests/gui/capture-screens.py [outdir]

TUNA_HIGH_CONTRAST=1 renders and checks every page with that palette.
TUNA_TEXT_SCALE above 1 (to 2) renders every page at that text size and fails
on truncated, clipped or unreachable content.
"""

import json
import os
import sys

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
# Qt Quick's scene graph wants a GL context; the software backend renders the
# same tree on the CPU, which is what a container with no DRM device needs.
os.environ.setdefault("QT_QUICK_BACKEND", "software")
os.environ["QML2_IMPORT_PATH"] = os.path.join(REPO, "tests", "qml-stubs")
os.environ["QML_IMPORT_PATH"] = os.environ["QML2_IMPORT_PATH"]

from PyQt6.QtCore import (QUrl, QTimer, QEventLoop, QMetaObject, Q_ARG,  # noqa: E402
                          QObject, QVariant, QPoint, QPointF, QRect, QRectF, QSizeF,
                          Qt)
from PyQt6.QtGui import QGuiApplication  # noqa: E402
from PyQt6.QtQml import (QQmlApplicationEngine, QQmlEngine,  # noqa: E402
                         QQmlExpression)
from PyQt6.QtQuick import QQuickWindow  # noqa: E402
from PyQt6.QtTest import QTest  # noqa: E402
from PyQt6 import sip  # noqa: E402

# The screen contract, the pixel audit and the capture fixtures live once, in
# shared/walkthrough/, for every frontend.
SHARED_WALKTHROUGH = os.path.normpath(os.path.join(REPO, "..", "..", "shared", "walkthrough"))
sys.path.insert(0, SHARED_WALKTHROUGH)
import capture_fixtures  # noqa: E402
import page_coverage  # noqa: E402
import parity_report  # noqa: E402
import pixel_audit  # noqa: E402

PAGES = [
    ("01-welcome", 0, "What the installer is about to do."),
    ("02-session", 1, "Live-session keyboard, language, timezone and network."),
    ("03-source", 2, "What to install: live system or a catalog image."),
    ("04-disk", 3, "Choose the target disk."),
    ("05-encryption", 4, "Encryption and filesystem choice."),
    ("06-account", 5, "The account the install creates."),
    ("07-confirm", 6, "The last screen before anything is written."),
    ("08-progress", 7, "The install, with live log."),
    ("09-done", 8, "Finished."),
    ("10-recovery", 8, "A TPM install: the recovery key, and restart held "
                       "until it is acknowledged."),
    ("11-tour", 8, "The selected image's tour slides."),
    ("12-cancel-confirm", 7, "Cancel asks first: the install continues "
                             "until the user confirms."),
    ("13-cancelled", 8, "The end of an install that the user cancelled."),
    ("14-offline", 2, "An image that needs a download, and no network: "
                      "Continue is held."),
    ("15-rst", 9, "Intel RST hides a disk: warn and continue."),
    ("16-wipe", 10, "The disk holds data: free space or whole disk."),
    ("17-prerelease", 11, "The image is a pre-release."),
    ("18-eula", 12, "The terms of use, gated on the accept tick."),
    ("19-recovery", 13, "The recovery key on its own screen."),
    ("20-handoff", 14, "Hand the installed system over."),
    ("21-qr", 13, "The recovery key as a QR code."),
    ("22-failed", 8, "The end of an install that failed."),
]

# The button that leaves each step, by frame.
NEXT_BUTTONS = {"02-session": "sessionNextButton", "03-source": "sourceNextButton",
                "04-disk": "diskNextButton", "05-encryption": "encryptionNextButton",
                "06-account": "accountNextButton", "07-confirm": "confirmInstallButton",
                "14-offline": "sourceNextButton",
                "16-wipe": "wipeContinueButton",
                "17-prerelease": "prereleaseContinueButton",
                "18-eula": "eulaContinueButton",
                "19-recovery": "recoveryContinueButton"}

# The account page's fields, filled the way a user would leave them: the
# account frame shows them, and the confirm frame names the user. Neutral
# values; the passwords are dots on screen.
ACCOUNT = {"username": "alex", "fullname": "Alex Example",
           "userPassword": "capture", "userPasswordConfirm": "capture"}

# Pages by role, so the checks below do not hard-code positions twice.
PROGRESS_PAGE = 7
DONE_PAGE = 8
EULA_PAGE = 12

# The recovery event is synthesised (no CI runner does a TPM install), but it
# goes in through appendLog(), the function a real install calls, so this
# frame exercises the parse rather than a property assignment that would keep
# passing if the parse broke.
RECOVERY_EVENT = capture_fixtures.RECOVERY_EVENT

# The install screen, caught in flight: fisherman's real newline-delimited
# JSON transcript (shared/progress/), truncated part-way through the image
# pull so the bar sits mid-way rather than at either end.
#
# This was seven hand-written "[n/9] " lines naming a specific image ref, and
# it was assigned straight to the `installLog` property — so the capture
# painted text into the log pane and never called appendLog() at all. The bar
# and the step caption were therefore never exercised by this harness in
# either direction, while docs/PARITY.md credited this frontend with a
# working progress bar. (fisherman does not emit that prefix, so the parser
# it was feeding could not have matched it anyway.)
#
# Naming a product in a fixture was the second problem: it put that product's
# image ref into the rendered docs for everyone who rebrands this installer.
fixture_lines = capture_fixtures.fixture_log

_PROBE_EXPECTED = os.path.join(REPO, "..", "..", "shared", "probe", "fixtures",
                               "laptop.expected.json")



CAPTURE_CATALOG = os.path.join(SHARED_WALKTHROUGH, "capture-catalog.json")


def capture_leaves(offline_images):
    """{imgref: leaf} in the shape `catalog` prints (installer/catalog.go)
    for shared/walkthrough/capture-catalog.json. The leaves come from the
    reference reader (shared/catalog/resolve.py), which the backend's own
    test holds to the same fixture; the node's words and tour come from the
    node, as the backend reads them."""
    import importlib.util
    spec = importlib.util.spec_from_file_location("shared_catalog_resolve", os.path.join(
        SHARED_WALKTHROUGH, "..", "catalog", "resolve.py"))
    resolve = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(resolve)
    catalog = resolve.load(CAPTURE_CATALOG)
    nodes = {}

    def walk(items, registry, carousel):
        for node in items:
            registry_here = node.get("registry", registry)
            carousel_here = node.get("carousel", carousel)
            if node.get("imgref"):
                nodes[node["imgref"]] = (node, carousel_here)
            elif node.get("tag"):
                nodes[f"{registry_here}:{node['tag']}"] = (node, carousel_here)
            walk(node.get("children") or [], registry_here, carousel_here)

    walk(catalog["images"], "", [])
    out = {}
    for leaf in resolve.leaves(catalog):
        node, carousel = nodes[leaf["imgref"]]
        shown = dict(leaf, desc=node.get("desc", ""),
                     carousel=[dict({"image": ""}, **slide) for slide in carousel])
        shown["recipe"] = resolve.recipe_fragment(leaf, offline_images=offline_images)["recipe"]
        out[leaf["imgref"]] = shown
    return out
RECOVERY_KEY = capture_fixtures.RECOVERY_KEY


def qr_grid(key):
    """A real QR matrix for the key, as the backend's `recovery-key`
    answer carries it: {"size", "cells"} row by row, 1 for a dark module."""
    import qrcode
    qr = qrcode.QRCode(border=4)
    qr.add_data(key)
    qr.make()
    cells = [1 if dark else 0 for row in qr.get_matrix() for dark in row]
    size = int(len(cells) ** 0.5)
    return {"size": size, "cells": cells}


def find_item(root, name):
    """The QQuickItem with this objectName, searched down the VISUAL tree.

    findChild() walks the QObject tree, which does not reach items a QML
    component parents visually rather than by ownership — the sibling KDE
    harness reported its progress bar missing on a screen that was rendering
    beside it for exactly that reason. childItems() is what "on the screen"
    means.
    """
    if root is None:
        return None
    if root.objectName() == name:
        return root
    for child in root.childItems():
        found = find_item(child, name)
        if found is not None:
            return found
    return None


def assert_progress_bar_drawn(window, image, out=sys.stderr):
    """Is the progress bar's filled part actually on the screen?

    The pixel audit cannot answer this and was never meant to: it measures ink
    over the whole frame, and the install screen supplies plenty from the log
    text alone. The KDE frontend shipped a bar that laid out at full width,
    reported itself visible and opaque, and painted nothing — and passed every
    check in this repository, its capture job included, because a page with a
    populated log looks populated either way.

    This frontend is the one whose harness used to set `installLog` directly
    instead of calling appendLog(), so its bar was never exercised here at
    all. That is fixed; this stops it coming back.
    """
    fill = find_item(window.contentItem(), "installProgressFill")
    if fill is None:
        print("FAIL: no item named installProgressFill in the visual tree",
              file=out)
        return False

    track = fill.parentItem()
    share = fill.width() / track.width() if track and track.width() > 0 else 0.0
    print(f"    bar fill: {fill.width():.0f}x{fill.height():.0f} "
          f"({share:.1%} of track) visible={fill.isVisible()} "
          f"opacity={fill.opacity():.2f}", file=out)

    if fill.width() <= 0 or fill.height() <= 0 or not fill.isVisible():
        print("FAIL: the progress bar's fill has no drawable geometry", file=out)
        return False

    scale = image.width() / window.width()
    top_left = fill.mapToScene(QPointF(0, 0)) * scale
    rect = QRectF(top_left,
                  QSizeF(fill.width() * scale, fill.height() * scale)).toRect()
    rect = rect.intersected(QRect(0, 0, image.width(), image.height()))
    if rect.isEmpty():
        print("FAIL: the progress bar's fill maps to no pixels", file=out)
        return False

    background = image.pixel(2, 2)
    ink = sum(
        1
        for y in range(rect.top(), rect.bottom() + 1)
        for x in range(rect.left(), rect.right() + 1)
        if image.pixel(x, y) != background
    )
    if ink == 0:
        print(f"FAIL: the progress bar's fill covers {rect.width()}x"
              f"{rect.height()} pixels and every one is the page background "
              "— it is laid out but not painted", file=out)
        return False
    return True


def settle(ms=250):
    loop = QEventLoop()
    QTimer.singleShot(ms, loop.quit)
    loop.exec()


def audit(image, name):
    """Read the pixels back.

    A capture that only checks its PNGs exist will publish blank pages: the
    files are present, non-empty, and empty. Qt Quick makes that especially
    easy — grab before the first frame and you get a valid image of nothing.
    """
    # Every fourth pixel, and the theme is near-black, so "ink" is the LIGHT
    # pixels. `stddev` is the same "is the screen blank" measure tunaOS's VM
    # walkthrough takes with ImageMagick: reported only; the thresholds in
    # main() are this repo's and are unchanged.
    return {"name": name, "w": image.width(), "h": image.height(),
            **pixel_audit.qimage_stats(image, step=4,
                                       ink=lambda luma: luma > 60)}


def page_text(item, acc=None):
    """Every string the CURRENTLY VISIBLE page put in the QML scene.

    This is what the parity report matches tunaOS's screen keywords against.
    Reading the scene graph instead of OCRing the PNG is what lets this run
    with no tesseract and no GPU, and it cannot misread a glyph.

    Visibility is the whole trick. `installer.qml` builds all six pages up
    front inside a StackLayout, so a naive walk of the tree collects every
    page's text on every frame and credits every screen everywhere — the
    exact false-parity failure tunaOS's spec file warns about. QQuickItem's
    `visible` is EFFECTIVE visibility (a child of a hidden page reports
    False), so pruning on it isolates one page.
    """
    acc = [] if acc is None else acc
    for child in item.childItems():
        if not child.isVisible():
            continue
        text = child.property("text")
        if isinstance(text, str) and text.strip():
            acc.append(text)
        page_text(child, acc)
    return acc


def check_early_continue():
    """#651: Continue on the Session step before the backend has answered.

    `detect` says whether the daemon does the install, and `session-get` what
    the live session has. A Continue without them sent no region, and Confirm
    then listed the values that came later. So Continue waits, and what
    ConfigureTarget gets is what Confirm lists. Returns the failure, or "".

    A wizard of its own: it walks from the first screen, and the captures
    start from an untouched one.
    """
    engine = load_wizard()
    root = engine.rootObjects()[0]
    window = sip.cast(root, QQuickWindow)
    settle(300)

    def item(name):
        return find_item(window.contentItem(), name)

    def process(subcommand):
        for obj in root.findChildren(QObject):
            command = obj.property("command")
            command = command.toVariant() if hasattr(command, "toVariant") else command
            if command and subcommand in list(command):
                return obj
        raise LookupError(f"the wizard has no {subcommand} Process")

    def call(method):
        QMetaObject.invokeMethod(root, method)

    session, detect, configure = (process(p) for p in ("session-get", "detect", "configure-target"))
    button = item("sessionNextButton")
    region = {"locale": "en_US.UTF-8", "keymap": "us", "timeZone": "UTC"}

    def press_continue():
        # The button, and Enter, which does not look at the button.
        if button.property("enabled"):
            QMetaObject.invokeMethod(button, "clicked")
        call("advance")
        settle(100)

    def confirm():
        return {name: item(name).property("text")
                for name in ("confirmLocale", "confirmKeyboard", "confirmTimezone")}

    root.setProperty("isLive", True)
    root.setProperty("daemonMode", True)
    session.setProperty("held", True)
    call("advance")
    settle(100)
    if root.property("currentPage") != 1:
        return "Install now did not open the Session step"
    press_continue()
    if button.property("enabled") or root.property("currentPage") != 1 or configure.property("written"):
        return ("Continue went on before session-get answered, and sent "
                f"{configure.property('written')!r}")
    QMetaObject.invokeMethod(session, "answer")
    settle(100)
    if not button.property("enabled"):
        return "Continue is still held after session-get answered"

    # The same wait for `detect`: until then the wizard does not know that
    # there is a daemon to send the region to.
    detect.setProperty("held", True)
    detect.setProperty("running", True)
    root.setProperty("detected", False)
    press_continue()
    if button.property("enabled") or root.property("currentPage") != 1:
        return "Continue went on before detect answered"
    facts = json.loads(detect.property("fixtures").toVariant()["detect"])
    detect.setProperty("fixtures", {"detect": json.dumps(dict(facts, isLive=True, daemon=True))})
    QMetaObject.invokeMethod(detect, "answer")
    settle(100)
    press_continue()
    sent = json.loads(configure.property("written") or "{}")
    if root.property("currentPage") != 2 or sent != region:
        return f"Continue with nothing changed sent {sent!r}, not {region!r}"
    want = {"confirmLocale": "English (US)", "confirmKeyboard": "English (US)", "confirmTimezone": "UTC"}
    if confirm() != want:
        return f"Confirm lists {confirm()!r}, not what was sent"
    # Confirm lists what was sent, also when the session is read again.
    root.setProperty("localeName", "de_DE.UTF-8")
    settle(50)
    if confirm() != want:
        return f"Confirm lists {confirm()!r}, which was never sent"

    # The recipe backend gets the same region.
    recipe = QQmlExpression(QQmlEngine.contextForObject(root), root, "JSON.stringify(regionRecipe())")
    got = json.loads(recipe.evaluate()[0])
    if got != {"locale": "en_US.UTF-8", "keyboard": {"layout": "us"}, "timezone": "UTC"}:
        return f"the recipe gets {got!r}"

    # A session-get that fails is no dead end.
    root.setProperty("currentPage", 0)
    session.setProperty("fixtures", {})
    call("advance")
    settle(50)
    if button.property("enabled"):
        return "Continue is live while session-get runs again"
    QMetaObject.invokeMethod(session, "answer")
    settle(100)
    if not button.property("enabled"):
        return "Continue stays held after session-get failed"
    return ""


def load_wizard():
    """A new wizard. `captureEnv` is what the stubbed Quickshell.env()
    reads; only the variables named here reach the QML."""
    engine = QQmlApplicationEngine()
    engine.rootContext().setContextProperty("captureEnv", {
        name: os.environ[name]
        for name in ("TUNA_HIGH_CONTRAST", "TUNA_TEXT_SCALE")
        if name in os.environ})
    engine.load(QUrl.fromLocalFile(os.path.join(REPO, "ui", "installer.qml")))
    return engine


def luminance(colour):
    """WCAG relative luminance of an opaque QColor."""
    def linear(c):
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    return (0.2126 * linear(colour.redF()) + 0.7152 * linear(colour.greenF())
            + 0.0722 * linear(colour.blueF()))


# Text and the surface it is drawn on. WCAG AAA asks 7:1.
CONTRAST_PAIRS = [(text, surface)
                  for text in ("surfaceText", "surfaceVariantText", "primary",
                               "warning", "error", "success")
                  for surface in ("surface", "surfaceContainerLow",
                                  "surfaceContainerHigh")
                  ] + [("primaryText", "primary"), ("errorText", "error"),
                       ("primaryContainerText", "primaryContainer"),
                       ("selectionMark", "primaryContainer")]


def check_high_contrast():
    """#754: TUNA_HIGH_CONTRAST=1 gives a palette with 7:1 text, outlines
    the rows, cards, combo boxes and tonal buttons, whose fills are close to
    the page, and shows which control has the keyboard focus. Returns the
    failure, or "".
    """
    before = os.environ.get("TUNA_HIGH_CONTRAST")
    os.environ["TUNA_HIGH_CONTRAST"] = "1"
    try:
        engine = load_wizard()
    finally:
        if before is None:
            del os.environ["TUNA_HIGH_CONTRAST"]
        else:
            os.environ["TUNA_HIGH_CONTRAST"] = before
    root = engine.rootObjects()[0]
    window = sip.cast(root, QQuickWindow)
    settle(300)

    def theme(token):
        expr = QQmlExpression(QQmlEngine.contextForObject(root), root, f"Theme.{token}")
        return expr.evaluate()[0]

    low = []
    for text, surface in CONTRAST_PAIRS:
        a, b = sorted((luminance(theme(text)), luminance(theme(surface))))
        ratio = (b + 0.05) / (a + 0.05)
        if ratio < 7:
            low.append(f"{text} on {surface} {ratio:.1f}:1")
    if low:
        return "under 7:1 in high contrast: " + ", ".join(low)

    return check_outlines(root, window, theme)


def of_type(item, name):
    """The visible items of this QML type under `item`, in visual order."""
    for child in item.childItems():
        if not child.isVisible():
            continue
        if child.metaObject().className().startswith(name + "_QMLTYPE"):
            yield child
        yield from of_type(child, name)


def check_outlines(root, window, theme):
    """The pixel half of check_high_contrast(). `window` shows the high
    contrast wizard. Returns the failure, or "".
    """
    window.requestActivate()
    root.setProperty("sessionLoaded", True)
    root.setProperty("detected", True)

    def show(page):
        root.setProperty("currentPage", page)
        settle(300)

    def pixel(item, y):
        """The luminance `y` pixels below the top edge of `item`, mid-width."""
        image = window.grabWindow()
        at = item.mapToScene(QPointF(item.width() / 2, y)) * (image.width() / window.width())
        return luminance(image.pixelColor(int(at.x()), int(at.y())))

    def contrast(a, b):
        low, high = sorted((a, b))
        return (high + 0.05) / (low + 0.05)

    def focus(item):
        item.forceActiveFocus(Qt.FocusReason.TabFocusReason)
        settle(400)

    page_surface = luminance(theme("surfaceContainerHigh"))

    def outlined(item, y=0.5):
        return contrast(pixel(item, y), page_surface) >= 3

    def ring_has_gap(button):
        """A light ring outside the button, and 2 dark pixels between them."""
        focus(button)
        return (all(pixel(button, y) < 0.1 for y in (-0.5, -1.5))
                and any(pixel(button, -y - 0.5) > 0.4 for y in range(2, 10)))

    show(1)
    content = window.contentItem()
    network = find_item(content, "sessionNetworkSettings")
    network.setProperty("visible", True)
    settle(100)
    if not outlined(network):
        return "a tonal button has no visible edge"
    cards = list(of_type(content, "DCard"))
    if not cards or not all(outlined(card) for card in cards):
        return "a card has no visible edge"
    for name in ("sessionKeyboard", "sessionLocale", "sessionTimezone"):
        combo = find_item(content, name)
        combo.setProperty("focus", False)
        settle(100)
        # The third pixel is the fill at rest, and the outline with focus.
        if not outlined(combo) or outlined(combo, 2.5):
            return f"{name} has no 1px edge at rest"
        focus(combo)
        if not outlined(combo, 2.5):
            return f"{name} looks the same with keyboard focus"

    for page, name in ((1, "sessionNextButton"), (1, "sessionNetworkSettings"),
                       (6, "confirmInstallButton")):
        show(page)
        button = find_item(content, name)
        # Continue and Install are held until the wizard has its answers.
        button.setProperty("enabled", True)
        button.setProperty("visible", True)
        settle(300)
        if not ring_has_gap(button):
            return f"the focus ring of {name} has no gap to the button"

    show(4)
    rows = list(of_type(content, "DListItem"))
    if not rows:
        return "the encryption page has no rows"
    row = rows[-1]
    row.setProperty("isSelected", False)
    settle(400)
    if not outlined(row):
        return "a row has no visible edge"
    row.setProperty("isSelected", True)
    settle(400)
    focus(row)
    if contrast(pixel(row, 1.5), luminance(theme("primaryContainer"))) < 3:
        return "the focus ring of a selected row does not show"
    return ""


def check_daemon_filesystem():
    """#747: the daemon copies the medium's root, so Confirm shows that
    filesystem, or no row, and the Advanced page offers no choice. The recipe
    path keeps both. Returns the failure, or "".
    """
    engine = load_wizard()
    root = engine.rootObjects()[0]
    window = sip.cast(root, QQuickWindow)
    settle(300)

    # `visible` of an item on a page that is not current is false for every
    # item, so each one is read on its own page.
    def shown(page, name):
        root.setProperty("currentPage", page)
        settle(100)
        item = find_item(window.contentItem(), name)
        if item is None:
            raise LookupError(f"no item {name}")
        return item

    def seen():
        row = shown(6, "confirmFilesystem")
        row = row.property("text") if row.property("visible") else None
        return row, shown(4, "filesystemCard").property("visible")

    for daemon, medium, row, choice in (
            (False, "", "xfs", True), (True, "btrfs", "btrfs", False),
            (True, "", None, False)):
        root.setProperty("daemonMode", daemon)
        root.setProperty("mediumFilesystem", medium)
        got = seen()
        if got != (row, choice):
            return (f"daemon={daemon} medium={medium!r}: Confirm row and "
                    f"choice are {got!r}, not {(row, choice)!r}")
    return ""


# The names the shared harness and a screen reader get (#753), by objectName.
FIELD_NAMES = {
    "sessionKeyboard": "Keyboard", "sessionLocale": "Language",
    "sessionTimezone": "Timezone", "sourceSearch": "Search images",
    "passphraseField": "Passphrase",
    "passphraseConfirmField": "Confirm passphrase",
    "accountUsername": "Username", "accountFullname": "Full name",
    "accountPassword": "Password", "accountPasswordConfirm": "Password again",
    "hostnameField": "Hostname", "installLogArea": "Install log",
    "recoveryQrCode": "Recovery Key QR Code",
    "tourPreviousButton": "Previous slide", "tourNextButton": "Next slide",
}


def check_accessible_names():
    """#753: every control has a screen reader name, every page one heading,
    and every overlay card is a named dialog. This reads the QML attributes,
    not an AT-SPI tree (docs/harness.md). Returns the failure, or "".
    """
    engine = QQmlApplicationEngine()
    engine.load(QUrl.fromLocalFile(os.path.join(REPO, "ui", "installer.qml")))
    root = engine.rootObjects()[0]
    window = sip.cast(root, QQuickWindow)
    settle(300)

    def qml(obj, expression):
        value = QQmlExpression(QQmlEngine.contextForObject(root), obj, expression)
        return value.evaluate()[0]

    def items(item, visible_only=False):
        for child in item.childItems():
            if not visible_only or child.isVisible():
                yield child
                yield from items(child, visible_only)

    named, dialogs = {}, []
    for item in items(window.contentItem()):
        kind = item.metaObject().className()
        name = qml(item, "Accessible.name")
        if kind.startswith(("DTextField", "DButton", "DListItem", "QQuickComboBox",
                            "QQuickTextArea")) and not name.strip():
            return f"a {kind.split('_')[0]} ({item.objectName()!r}) has no name"
        if kind.startswith("DTextField") and item.objectName() not in FIELD_NAMES:
            return f"a DTextField {item.objectName()!r} is not in FIELD_NAMES"
        if item.objectName() in FIELD_NAMES:
            named[item.objectName()] = name
        if qml(item, "Accessible.role === Accessible.Dialog"):
            dialogs.append(name)
    for object_name, want in FIELD_NAMES.items():
        if named.get(object_name) != want:
            return f"{object_name} is named {named.get(object_name)!r}, not {want!r}"
    if len(dialogs) != 5 or not all(dialogs):
        return f"the five overlay cards are not named dialogs: {dialogs!r}"

    with open(os.path.join(REPO, "ui", "installer.qml"), encoding="utf-8") as fh:
        pages = page_coverage.qml_page_names(fh.read())
    for page, page_name in enumerate(pages):
        root.setProperty("currentPage", page)
        settle(50)
        headings = [(qml(item, "Accessible.name"), item.property("text"))
                    for item in items(window.contentItem(), visible_only=True)
                    if qml(item, "Accessible.role === Accessible.Heading")]
        if len(headings) != 1 or not headings[0][0] or headings[0][0] != headings[0][1]:
            return f"page {page} ({page_name}) has the headings {headings!r}, not one"
    return ""


# The type tokens of Theme.qml at scale 1.
FONT_TOKENS = {"fontSizeSmall": 12, "fontSizeMedium": 14, "fontSizeLarge": 16,
               "fontSizeXLarge": 20, "fontSizeXXLarge": 28,
               "fontSizeDisplay": 36}


def text_scale(value):
    """The scale Theme.qml must make of this TUNA_TEXT_SCALE value."""
    try:
        number = float(value)
    except ValueError:
        return 1.0
    return min(2.0, max(1.0, number)) if number > 0 else 1.0


def check_text_scale():
    """#754: TUNA_TEXT_SCALE multiplies every type token, within 1 to 2; an
    unset or invalid value changes nothing. Returns the failure, or "".
    """
    before = os.environ.get("TUNA_TEXT_SCALE")
    try:
        for value in (None, "", "large", "-2", "0", "0.5", "1.25", "1.5", "3"):
            os.environ.pop("TUNA_TEXT_SCALE", None)
            if value is not None:
                os.environ["TUNA_TEXT_SCALE"] = value
            engine = load_wizard()
            root = engine.rootObjects()[0]
            for token, size in FONT_TOKENS.items():
                got = QQmlExpression(QQmlEngine.contextForObject(root), root,
                                     f"Theme.{token}").evaluate()[0]
                want = int(size * text_scale(value or "") + 0.5)
                if got != want:
                    return (f"TUNA_TEXT_SCALE={value!r}: Theme.{token} is "
                            f"{got!r}, not {want}")
    finally:
        os.environ.pop("TUNA_TEXT_SCALE", None)
        if before is not None:
            os.environ["TUNA_TEXT_SCALE"] = before
    return ""


# What a user reads or operates.
LAYOUT_KINDS = ("QQuickText", "QQuickTextInput", "QQuickTextEdit",
                "QQuickAbstractButton", "QQuickComboBox")


def layout_problems(window):
    """Each visible text and control that is truncated, that is smaller than
    what it holds, or that lies outside the window or a clipping parent with
    no Flickable or ListView to scroll it into view."""
    problems = []

    def check(item):
        label = item.objectName() or item.property("text") or item.metaObject().className()
        label = repr(str(label)[:60])
        if item.inherits("QQuickText"):
            if item.property("truncated"):
                problems.append(f"{label} is truncated")
            if (item.property("contentWidth") > item.width() + 1
                    or item.property("contentHeight") > item.height() + 1):
                problems.append(f"{label} is clipped by its own box")
        elif item.inherits("QQuickTextInput"):
            if item.property("contentHeight") > item.height() + 1:
                problems.append(f"{label} is clipped by its own box")
        rect = QRectF(0, 0, item.width(), item.height())
        at, parent = item, item.parentItem()
        while parent is not None:
            rect = at.mapRectToItem(parent, rect)
            box = QRectF(0, 0, parent.width(), parent.height())
            if parent.inherits("QQuickFlickable"):
                content = parent.property("contentItem")
                inside = parent.mapRectToItem(content, rect)
                left, top = parent.property("originX"), parent.property("originY")
                # A log or a text field scrolls its own long content.
                if not item.inherits("QQuickTextEdit") and (
                        inside.left() < left - 1 or inside.top() < top - 1
                        or inside.right() > left + max(parent.property("contentWidth"), box.width()) + 1
                        or inside.bottom() > top + max(parent.property("contentHeight"), box.height()) + 1
                        or rect.width() > box.width() + 1
                        or rect.height() > box.height() + 1):
                    problems.append(f"{label} cannot be scrolled into view")
                    return
                # Scrolled into view: go on with where it then is.
                rect.moveLeft(max(0, min(rect.left(), box.width() - rect.width())))
                rect.moveTop(max(0, min(rect.top(), box.height() - rect.height())))
                rect = rect.intersected(box)
            elif parent.clip() and not box.adjusted(-1, -1, 1, 1).contains(rect):
                problems.append(f"{label} is clipped by its parent")
                return
            at, parent = parent, parent.parentItem()
        rect = at.mapRectToScene(rect)
        if not QRectF(-1, -1, window.width() + 2, window.height() + 2).contains(rect):
            problems.append(f"{label} is outside the window at "
                            f"{rect.x():.0f},{rect.y():.0f} {rect.width():.0f}x{rect.height():.0f}")

    def walk(item):
        for child in item.childItems():
            if not child.isVisible():
                continue
            if any(child.inherits(kind) for kind in LAYOUT_KINDS) and (
                    not child.inherits("QQuickText") or child.property("text")):
                check(child)
            walk(child)

    walk(window.contentItem())
    return problems


def check_fresh_layout():
    """#754: a wizard that has just started has all of its text and controls
    in the window, the hint bar included, at the default text size and at
    larger ones. No other page is visited first: a page that was never shown
    is not yet at its real width, and the captured frames come after other
    pages have been. Returns the failure, or "".
    """
    before = os.environ.get("TUNA_TEXT_SCALE")
    try:
        for scale in (None, "1.5", "2"):
            os.environ.pop("TUNA_TEXT_SCALE", None)
            if scale is not None:
                os.environ["TUNA_TEXT_SCALE"] = scale
            # One new wizard for each: the first screen, then pages that are
            # reached before the ones that scroll have been shown, then
            # those themselves.
            for name in ("Welcome", "Disk", "Encryption", "Confirm",
                         "Session", "Source", "Account"):
                engine = load_wizard()
                root = engine.rootObjects()[0]
                window = sip.cast(root, QQuickWindow)
                settle(300)
                page = QQmlExpression(
                    QQmlEngine.contextForObject(root), root,
                    f"pageNames.indexOf(qsTr('{name}'))").evaluate()[0]
                root.setProperty("currentPage", page)
                settle(300)
                problems = layout_problems(window)
                if page < 0 or problems:
                    return (f"a new wizard with TUNA_TEXT_SCALE={scale!r}, on "
                            f"{name}: " + ("; ".join(problems) or "no such page"))
    finally:
        os.environ.pop("TUNA_TEXT_SCALE", None)
        if before is not None:
            os.environ["TUNA_TEXT_SCALE"] = before
    return ""


def focus_problem(window):
    """Why the control with the keyboard focus cannot be seen, or ""."""
    item = window.activeFocusItem()
    label = item.objectName() or item.property("primaryText") or item.property("text")
    label = repr(str(label or item.metaObject().className())[:60])
    rect = item.mapRectToScene(QRectF(0, 0, item.width(), item.height()))
    boxes = [QRectF(0, 0, window.width(), window.height())]
    parent = item.parentItem()
    while parent is not None:
        if parent.clip():
            boxes.append(parent.mapRectToScene(QRectF(0, 0, parent.width(), parent.height())))
        parent = parent.parentItem()
    for box in boxes:
        seen = rect.intersected(box)
        # A control larger than its view (the log) has to fill the view.
        if (seen.height() < min(rect.height(), box.height()) - 1
                or seen.width() < min(rect.width(), box.width()) - 1):
            return (f"the focused {label} is out of view at {rect.x():.0f},"
                    f"{rect.y():.0f} {rect.width():.0f}x{rect.height():.0f}")
    return ""


def load_keyboard_wizard():
    """A new wizard with enough on each page for Tab to reach every kind of
    control: the probe's disks, the capture catalog, a passphrase choice,
    terms of use and a recovery key."""
    with open(_PROBE_EXPECTED, encoding="utf-8") as fh:
        probed = json.load(fh)
    with open(os.path.join(REPO, "installer", "encryption-choices.json"), encoding="utf-8") as fh:
        choices = json.load(fh)["choices"]
    leaves = list(capture_leaves(probed["offline_images"]).values())
    engine = load_wizard()
    root = engine.rootObjects()[0]
    window = sip.cast(root, QQuickWindow)
    for name, value in (
            ("disks", probed["disks"]), ("disksProbed", True),
            ("selectedDisk", probed["disks"][0]), ("hasTpm", True),
            ("encryptionChoices", choices), ("netConnected", True),
            ("netChecked", True), ("isLive", True), ("sessionLoaded", True),
            ("keyboardLayouts", ["us", "de"]), ("localeList", ["en_US.UTF-8"]),
            ("timezoneList", ["UTC"]), *ACCOUNT.items(),
            ("eulaInfo", {"present": True, "text": "Example terms. " * 100}),
            ("recoveryKey", "abcd-" * 8)):
        root.setProperty(name, value)
    QMetaObject.invokeMethod(root, "loadCatalog", Q_ARG(QVariant, {
        "path": "", "skipped": [], "default_image": leaves[0]["imgref"],
        "selected": leaves[0]["imgref"], "leaves": leaves,
        "machine": {"has_nvidia": False, "is_live": True,
                    "offline_images": probed["offline_images"]},
        "live_leaf": None, "live_needs_user_creation": True}))
    root.setProperty("catalogLoaded", True)
    root.setProperty("encType", next(c["type"] for c in choices if c["needs_passphrase"]))
    settle(300)
    return engine, root, window, probed


def check_keyboard_focus():
    """#754: the control that Tab or Shift+Tab gives the keyboard focus is
    in view, and a mouse press does not scroll. Returns the failure, or "".
    """
    before = os.environ.get("TUNA_TEXT_SCALE")
    problems = []

    def check(window, where):
        problem = focus_problem(window)
        if problem:
            # Let a move that is still under way finish.
            settle(200)
            problem = focus_problem(window)
        if problem and f"{where}: {problem}" not in problems:
            problems.append(f"{where}: {problem}")

    try:
        for scale in ("1", "1.5", "2"):
            os.environ["TUNA_TEXT_SCALE"] = scale
            engine, root, window, probed = load_keyboard_wizard()
            window.requestActivate()
            names = QQmlExpression(QQmlEngine.contextForObject(root), root,
                                   "pageNames.length").evaluate()[0]
            for page in range(names):
                name = QQmlExpression(QQmlEngine.contextForObject(root), root,
                                      f"pageNames[{page}]").evaluate()[0]
                root.setProperty("currentPage", page)
                settle(100)
                for modifier, key in ((Qt.KeyboardModifier.NoModifier, Qt.Key.Key_Tab),
                                      (Qt.KeyboardModifier.ShiftModifier, Qt.Key.Key_Backtab)):
                    # More presses than any page has controls.
                    for _ in range(24):
                        QTest.keyClick(window, key, modifier)
                        settle(20)
                        item = window.activeFocusItem()
                        if item is None or item == window.contentItem():
                            continue
                        check(window, f"TUNA_TEXT_SCALE={scale}, {name}")
                        # Selecting a row can change the text around it, and
                        # so move it.
                        if item.property("primaryText") is not None:
                            QTest.keyClick(window, Qt.Key.Key_Space)
                            settle(100)
                            check(window, f"TUNA_TEXT_SCALE={scale}, {name}, after Space")

            # A press with the mouse does not scroll: the list would move
            # under the pointer, and under a drag.
            root.setProperty("currentPage", 3)
            root.setProperty("gatesAccepted", True)
            settle(200)
            if scale == "1":
                continue  # every disk row is in view
            disks = find_item(window.contentItem(), "diskList")
            disks.setProperty("contentY", disks.property("originY"))
            settle(100)
            bottom = disks.mapToScene(QPointF(0, disks.height())).y()
            point = QPoint(int(window.width() / 2), int(bottom - 2))
            start = disks.property("contentY")
            QTest.mousePress(window, Qt.MouseButton.LeftButton,
                             Qt.KeyboardModifier.NoModifier, point)
            settle(100)
            pressed = window.activeFocusItem()
            moved = disks.property("contentY") - start
            QTest.mouseRelease(window, Qt.MouseButton.LeftButton,
                               Qt.KeyboardModifier.NoModifier, point)
            settle(100)
            if moved:
                problems.append(f"TUNA_TEXT_SCALE={scale}: a mouse press moved the "
                                f"disk list by {moved:.0f}")
            elif (not pressed or pressed.mapToItem(disks, QPointF(0, 0)).y()
                    + pressed.height() <= disks.height()):
                problems.append(f"TUNA_TEXT_SCALE={scale}: no partly visible disk row to press")
    finally:
        os.environ.pop("TUNA_TEXT_SCALE", None)
        if before is not None:
            os.environ["TUNA_TEXT_SCALE"] = before
    return "; ".join(problems)


def check_tab_order():
    """#754: with more rows than a list can show, Tab visits the image and
    disk rows in index order and Shift+Tab in the reverse order, none
    skipped, also after a search. Returns the failure, or "".
    """
    before = os.environ.get("TUNA_TEXT_SCALE")
    problems = []
    images, disks = 20, 12

    def row_of(window, list_view):
        """The index of the row of `list_view` that has the focus, or None."""
        item = window.activeFocusItem()
        parent = item.parentItem() if item is not None else None
        if parent is None or parent != list_view.property("contentItem"):
            return None
        return int(item.property("index"))

    def walk(window, list_view, count, backwards):
        """Press Tab until two rounds of rows are seen (one, backwards).
        Returns the failure, or ""."""
        key, modifier = ((Qt.Key.Key_Backtab, Qt.KeyboardModifier.ShiftModifier)
                         if backwards else
                         (Qt.Key.Key_Tab, Qt.KeyboardModifier.NoModifier))
        seen = []
        wanted = count if backwards else count * 2
        for _ in range(count * 4):
            QTest.keyClick(window, key, modifier)
            settle(30)
            row = row_of(window, list_view)
            if row is not None:
                seen.append(row)
            if len(seen) >= wanted:
                break
        step = -1 if backwards else 1
        start = count - 1 if backwards else 0
        want = [(start + step * n) % count for n in range(wanted)]
        if seen == want:
            return ""
        return f"{'Shift+Tab' if backwards else 'Tab'} visits the rows {seen}"

    try:
        for scale in ("1", "1.5", "2"):
            os.environ["TUNA_TEXT_SCALE"] = scale
            engine, root, window, probed = load_keyboard_wizard()
            window.requestActivate()
            leaf = next(iter(capture_leaves(probed["offline_images"]).values()))
            root.setProperty("isLive", False)
            many = [dict(leaf, imgref=f"ghcr.io/example/os:{n}", label=f"Image {n:02}",
                         name=f"Image {n:02}") for n in range(images)]
            root.setProperty("catalogLeaves", many)
            root.setProperty("disks", [dict(probed["disks"][0], path=f"/dev/disk{n}")
                                       for n in range(disks)])
            for name, object_name, count in (("Source", "sourceList", images),
                                             ("Disk", "diskList", disks)):
                page = QQmlExpression(QQmlEngine.contextForObject(root), root,
                                      f"pageNames.indexOf(qsTr('{name}'))").evaluate()[0]
                root.setProperty("currentPage", page)
                settle(300)
                list_view = find_item(window.contentItem(), object_name)
                passes = ["", " after a search"] if name == "Source" else [""]
                for after in passes:
                    if after:
                        root.setProperty("sourceFilter", "Image 1")
                        settle(100)
                        root.setProperty("sourceFilter", "")
                        settle(300)
                    where = f"TUNA_TEXT_SCALE={scale}, {name}{after}"
                    search = find_item(window.contentItem(), "sourceSearch")
                    if name == "Source":
                        search.forceActiveFocus()  # just before row 0
                    list_view.setProperty("contentY", list_view.property("originY"))
                    settle(100)
                    problem = walk(window, list_view, count, False)
                    if problem:
                        problems.append(f"{where}: {problem}")
                    # On to Back, then backwards from there.
                    for _ in range(count + 8):
                        item = window.activeFocusItem()
                        if item is not None and item.property("text") == "Back":
                            break
                        QTest.keyClick(window, Qt.Key.Key_Tab)
                        settle(30)
                    else:
                        problems.append(f"{where}: Tab never reaches Back")
                    problem = walk(window, list_view, count, True)
                    if problem:
                        problems.append(f"{where}: {problem}")
    finally:
        os.environ.pop("TUNA_TEXT_SCALE", None)
        if before is not None:
            os.environ["TUNA_TEXT_SCALE"] = before
    return "; ".join(problems)


# Longer than any label of today, as branding copy, a translation or a
# message of fisherman can be.
LONG_TEXT = "a considerably longer wording of this line, as a translation could be written"
# The copy keys that are shown as text, not on a button.
LONG_COPY = (
    "welcome_title", "welcome_subtitle", "confirm_title", "confirm_subtitle",
    "confirm_body", "confirm_warning", "confirm_plan_title", "progress_title",
    "progress_note", "done_title", "done_cancelled_title", "done_failed_title",
    "done_subtitle", "store_label", "recovery_key_title", "recovery_key_body",
    "requirements_title", "source_reuse_title", "filesystem_zfs_label",
    "encryption_none_label", "encryption_luks_passphrase_label",
    "encryption_tpm2_luks_label", "encryption_tpm2_luks_passphrase_label")


def check_long_text():
    """#754: a long line from fisherman, the branding or the system wraps;
    it does not make a page wider than the window. Returns the failure, or "".
    """
    before = os.environ.get("TUNA_TEXT_SCALE")
    problems = []
    try:
        for scale in ("1", "1.5", "2"):
            os.environ["TUNA_TEXT_SCALE"] = scale
            engine, root, window, probed = load_keyboard_wizard()
            for name, value in (
                    ("branding", {"storeUrl": "https://example.com",
                                  "copy": {key: LONG_TEXT for key in LONG_COPY}}),
                    ("problems", {field: {"message": LONG_TEXT} for field in (
                        "hostname", "user.username", "encryption.passphrase",
                        "filesystem", "locale")}),
                    # A name with no space in it, at the longest useradd takes.
                    ("username", "w" * 32), ("userPasswordConfirm", "other"),
                    ("installStep", 3), ("installSteps", 9),
                    ("installStepName", LONG_TEXT),
                    ("localeName", "en_US.UTF-8"),
                    ("localeNames", {"en_US.UTF-8": LONG_TEXT}),
                    # A licence scrolls in its own box, however long.
                    ("eulaInfo", {"present": True, "text": "Example terms."}),
                    ("installSuccess", True)):
                root.setProperty(name, value)
            find_item(window.contentItem(), "passphraseField").setProperty("text", "one")
            find_item(window.contentItem(), "passphraseConfirmField").setProperty("text", "two")
            names = QQmlExpression(QQmlEngine.contextForObject(root), root,
                                   "pageNames.length").evaluate()[0]
            for page in range(names):
                name = QQmlExpression(QQmlEngine.contextForObject(root), root,
                                      f"pageNames[{page}]").evaluate()[0]
                root.setProperty("currentPage", page)
                settle(200)
                found = layout_problems(window)
                if found:
                    problems.append(f"TUNA_TEXT_SCALE={scale}, {name}: "
                                    + "; ".join(found[:4]))
    finally:
        os.environ.pop("TUNA_TEXT_SCALE", None)
        if before is not None:
            os.environ["TUNA_TEXT_SCALE"] = before
    return "; ".join(problems)


def check_eula_text():
    """The terms card shows its text: a short one, a long one, and the line
    for a file that could not be loaded.

    The card takes its height from its content. A Flickable that took its
    height from the card held both at 0, and the page showed a title over
    an empty card. The pixel audit passes such a page. Returns the failure,
    or "".
    """
    long_text = "\n\n".join(f"{n}. These terms govern the trial of this image."
                            for n in range(1, 61))
    before = os.environ.get("TUNA_TEXT_SCALE")
    try:
        for scale in ("1", "2"):
            os.environ["TUNA_TEXT_SCALE"] = scale
            engine = load_wizard()
            root = engine.rootObjects()[0]
            window = sip.cast(root, QQuickWindow)
            settle(300)
            root.setProperty("currentPage", EULA_PAGE)
            for case, info, button_name in (
                    ("short", {"present": True, "text": "Example Terms of Use."},
                     "eulaContinueButton"),
                    ("long", {"present": True, "text": long_text}, "eulaContinueButton"),
                    ("unreadable", {"present": True, "unreadable": True}, "eulaPowerButton")):
                root.setProperty("eulaInfo", info)
                settle(200)
                where = f"{case} terms at text scale {scale}"
                text, view, button, title = (
                    find_item(window.contentItem(), name)
                    for name in ("eulaText", "eulaScroll", button_name, "eulaTitle"))
                if not text.isVisible() or not text.property("text") or text.height() <= 0:
                    return f"{where}: there is no visible text"
                # The text has its own height even when the view clips it all.
                if view.height() < text.height() / text.property("lineCount"):
                    return f"{where}: the view is {view.height():.0f} high, less than one line"
                if case == "long":
                    if view.height() >= view.property("contentHeight"):
                        return f"{where}: the text does not scroll"
                elif view.height() < text.height():
                    return f"{where}: the view cuts a text that fits"
                if not button.isVisible():
                    return f"{where}: {button_name} is not visible"
                # The column, the content of its ScrollArea, the ScrollArea.
                column = title.parentItem()
                page = column.parentItem().parentItem()
                print(f"    {where}: view {view.height():.0f} of {text.height():.0f}, "
                      f"column {column.height():.0f} in page {page.height():.0f}",
                      file=sys.stderr)
                # Larger text may scroll the page; the default size must not.
                if scale == "1" and column.height() > page.height():
                    return f"{where}: the page is taller than its space"
    finally:
        os.environ.pop("TUNA_TEXT_SCALE", None)
        if before is not None:
            os.environ["TUNA_TEXT_SCALE"] = before
    return ""


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(REPO, "docs", "screenshots")
    os.makedirs(out, exist_ok=True)

    app = QGuiApplication(sys.argv)
    # The behaviour checks click and sample pixels at the default text size.
    # The frames below are the ones a large TUNA_TEXT_SCALE applies to.
    scale = os.environ.pop("TUNA_TEXT_SCALE", None)
    problem = check_early_continue()
    if problem:
        print(f"FAIL: {problem} (#651)", file=sys.stderr)
        return 1
    problem = check_accessible_names()
    if problem:
        print(f"FAIL: {problem} (#753)", file=sys.stderr)
        return 1
    problem = check_daemon_filesystem()
    if problem:
        print(f"FAIL: {problem} (#747)", file=sys.stderr)
        return 1
    problem = (check_high_contrast() or check_text_scale()
               or check_fresh_layout() or check_keyboard_focus()
               or check_tab_order() or check_long_text())
    if problem:
        print(f"FAIL: {problem} (#754)", file=sys.stderr)
        return 1
    problem = check_eula_text()
    if problem:
        print(f"FAIL: {problem}", file=sys.stderr)
        return 1

    if scale is not None:
        os.environ["TUNA_TEXT_SCALE"] = scale
    engine = load_wizard()
    if not engine.rootObjects():
        print("FAIL: installer.qml did not load — see QML errors above", file=sys.stderr)
        return 1

    root = engine.rootObjects()[0]
    # PyQt wraps the root as a bare QWindow because it has no binding for
    # QQuickApplicationWindow. The cast is what exposes grabWindow().
    window = sip.cast(root, QQuickWindow)
    settle(500)

    # The disks every frontend's capture shows: shared/probe/fixtures/laptop,
    # as fisherman's probe renders it (shared/probe/README.md) -- the exact
    # shape the backend's discover-disks prints, which installer/probe_test.go
    # pins against the same file. The pages are set directly, so the QML's
    # own discover-disks call never runs here.
    with open(_PROBE_EXPECTED, encoding="utf-8") as fh:
        probed = json.load(fh)
    root.setProperty("disks", probed["disks"])
    root.setProperty("disksProbed", True)
    root.setProperty("selectedDisk", probed["disks"][0])
    root.setProperty("hasTpm", probed["tpm_usable"])
    # The gate photographed on purpose: the fixture meets every requirement,
    # so the welcome frame would never show the blocking dialog the wizard
    # now puts up. RAM/CPU keep a "Continue anyway" path; UEFI would not.
    root.setProperty("unmet", ["ram", "cpu"])
    # The encryption choices the backend's `detect` reports: its embedded
    # copy of fisherman's encryption-choices.json.
    with open(os.path.join(REPO, "installer", "encryption-choices.json"), encoding="utf-8") as fh:
        root.setProperty("encryptionChoices", json.load(fh)["choices"])
    # The catalog the backend's `catalog` reports for the capture catalog
    # of every harness (shared/walkthrough/capture-catalog.json), joined
    # here against the probe's offline images the way the Source step does.
    # Stable and Beta are in the fixture's offline_images, so both rows read
    # "available offline"; Edge needs a download.
    leaves = capture_leaves(probed["offline_images"])
    STABLE, BETA, EDGE = (leaves[f"ghcr.io/example/os:{tag}"] for tag in ("stable", "beta", "edge"))
    # The leaf that ships tour slides.
    TOUR = next(leaf for leaf in leaves.values() if leaf["carousel"])
    CATALOG = {"path": "/etc/bootc-installer/images.json", "skipped": [],
               "default_image": "", "selected": "", "leaves": list(leaves.values()),
               "machine": {"has_nvidia": False, "is_live": False,
                           "offline_images": probed["offline_images"]},
               "live_leaf": None, "live_needs_user_creation": True}
    root.setProperty("offlineImages", probed["offline_images"])
    root.setProperty("netConnected", True)
    root.setProperty("netChecked", True)

    def call(method, *args):
        QMetaObject.invokeMethod(root, method, *[Q_ARG(QVariant, a) for a in args])

    def answer_netcheck(connected):
        """Replace the answer of the wizard's `netcheck` Process (the stub
        in tests/qml-stubs): what the backend would print on this machine."""
        for obj in root.findChildren(QObject):
            command = obj.property("command")
            command = command.toVariant() if hasattr(command, "toVariant") else command
            if command and "netcheck" in list(command):
                obj.setProperty("fixtures", {"netcheck": json.dumps(
                    {"connected": connected, "target": "", "tried": []})})
                return
        print("FAIL: the wizard has no netcheck Process", file=sys.stderr)
        sys.exit(1)

    def item(name):
        found = find_item(window.contentItem(), name)
        if found is None:
            print(f"FAIL: no item named {name} in the visual tree", file=sys.stderr)
            sys.exit(1)
        return found

    def process(subcommand):
        """The wizard's Process (the stub) that runs this backend subcommand."""
        for obj in root.findChildren(QObject):
            command = obj.property("command")
            command = command.toVariant() if hasattr(command, "toVariant") else command
            if command and subcommand in list(command):
                return obj
        print(f"FAIL: the wizard has no {subcommand} Process", file=sys.stderr)
        sys.exit(1)

    # #291, the Session step. On live media, with a current keyboard layout
    # that the host's list does not have ("us,de": localectl reports the X11
    # layout, list-keymaps does not), the field must show THAT value, and
    # Continue must send nothing and move on.
    root.setProperty("isLive", True)
    root.setProperty("keyboardLayouts", ["de", "us"])
    root.setProperty("keyboardLayout", "us,de")
    root.setProperty("localeList", ["de_DE.UTF-8", "en_US.UTF-8"])
    root.setProperty("localeName", "en_US.UTF-8")
    root.setProperty("timezoneList", ["UTC", "Europe/Berlin"])
    root.setProperty("timezoneName", "")
    # The values are set here, so session-get is not asked.
    root.setProperty("sessionLoaded", True)
    root.setProperty("currentPage", 1)
    settle(200)
    # A person reads names, and the install gets ids.
    root.setProperty("keyboardNames", {"de": "German", "us": "English (US)"})
    root.setProperty("localeNames", {"de_DE.UTF-8": "Deutsch (DE)", "en_US.UTF-8": "English (US)"})
    root.setProperty("timezoneNames", {"Europe/Berlin": "Berlin (Europe)"})
    settle(200)
    if item("sessionLocale").property("editText") != "English (US)":
        print(f"FAIL: the language field shows {item('sessionLocale').property('editText')!r}, not its name",
              file=sys.stderr)
        return 1
    item("sessionLocale").setProperty("editText", "Deutsch (DE)")
    expression = QQmlExpression(QQmlEngine.contextForObject(root), root, "JSON.stringify(regionPicks())")
    picks = json.loads(expression.evaluate()[0])
    if picks != {"locale": "de_DE.UTF-8"}:
        print(f"FAIL: the name 'Deutsch (DE)' is sent as {picks!r}", file=sys.stderr)
        return 1
    item("sessionLocale").setProperty("editText", "English (US)")
    shown = item("sessionKeyboard").property("editText")
    if shown != "us,de":
        print(f"FAIL: the keyboard field shows {shown!r}, not the session's "
              "own 'us,de' (#291: entry 0 was shown, then applied)", file=sys.stderr)
        return 1
    if item("sessionTimezone").property("editText") != "":
        print("FAIL: an unknown time zone shows an entry of the list", file=sys.stderr)
        return 1
    setter = process("session-set")
    call("advance")
    settle(200)
    if root.property("currentPage") != 2 or setter.property("written"):
        print(f"FAIL: Continue with nothing changed went to page "
              f"{root.property('currentPage')} and sent {setter.property('written')!r}",
              file=sys.stderr)
        return 1
    # One field changed: only that field is sent. The backend fails (no
    # systemd-localed, a polkit denial): a warning, and the wizard moves on.
    root.setProperty("currentPage", 1)
    item("sessionTimezone").setProperty("editText", "Europe/Berlin")
    setter.setProperty("exitCode", 1)
    call("advance")
    settle(200)
    sent = json.loads(setter.property("written") or "{}")
    if sent != {"timezone": "Europe/Berlin"}:
        print(f"FAIL: session-set was sent {sent!r}, not the one changed field",
              file=sys.stderr)
        return 1
    if root.property("currentPage") != 2 or not root.property("sessionWarning"):
        print("FAIL: a failed session-set did not move on with a warning "
              "(#291: the wizard stopped on step 2)", file=sys.stderr)
        return 1
    # Off live media nothing is sent, whatever the fields say.
    setter.setProperty("exitCode", 0)
    setter.setProperty("written", "")
    root.setProperty("isLive", False)
    root.setProperty("sessionFailed", False)
    root.setProperty("currentPage", 1)
    call("advance")
    settle(200)
    if root.property("currentPage") != 2 or setter.property("written"):
        print("FAIL: off live media the Session step sent settings to the host",
              file=sys.stderr)
        return 1
    root.setProperty("currentPage", 0)

    # #289: a catalog whose default the branding and the catalog do not name
    # selects NOTHING, and Continue on the Source step is held until the
    # user picks a row. The first row is never chosen for them.
    call("loadCatalog", CATALOG)
    root.setProperty("catalogLoaded", True)
    root.setProperty("currentPage", 2)
    settle(200)
    if root.property("sourceReady") or item("sourceNextButton").property("enabled"):
        print("FAIL: an image is selected, or Continue is live, with no "
              "default_image in the branding or the catalog (#289)", file=sys.stderr)
        return 1
    # The catalog names one: that leaf is the selection at the start, with
    # its filesystem and its choices.
    call("loadCatalog", dict(CATALOG, default_image=STABLE["imgref"],
                             selected=STABLE["imgref"]))
    settle(200)
    chosen = root.property("selectedLeaf")
    chosen = chosen.toVariant() if hasattr(chosen, "toVariant") else chosen
    if not chosen or chosen.get("imgref") != STABLE["imgref"]:
        print("FAIL: the catalog's default_image is not the selection", file=sys.stderr)
        return 1
    if root.property("filesystem") != "btrfs" or not item("sourceNextButton").property("enabled"):
        print("FAIL: the selected leaf's filesystem was not applied, or "
              "Continue is held with a selection", file=sys.stderr)
        return 1
    # A different leaf brings its own filesystem; the one before is not kept.
    call("selectLeaf", BETA)
    if root.property("filesystem") != "ext4" or root.property("needsUserCreation"):
        print("FAIL: selecting another leaf kept the old filesystem or the "
              "old account flag", file=sys.stderr)
        return 1
    call("selectLeaf", STABLE)
    root.setProperty("currentPage", 0)
    # The preflight's answer: lists from the host tools, connectivity up.
    root.setProperty("keyboardLayouts", ["us", "de"])
    root.setProperty("keyboardLayout", "us")
    root.setProperty("localeList", ["en_US.UTF-8", "de_DE.UTF-8"])
    root.setProperty("localeName", "en_US.UTF-8")
    root.setProperty("timezoneList", ["UTC", "Europe/Berlin"])
    root.setProperty("timezoneName", "Europe/Berlin")
    root.setProperty("netConnected", True)
    root.setProperty("sessionLoaded", True)
    # The persistent log `detect` names next to the progress page's copy.
    root.setProperty("logPath", "/home/user/.local/state/tuna-installer/install.log")
    for prop, value in ACCOUNT.items():
        root.setProperty(prop, value)
    if not root.property("accountReady"):
        print("FAIL: the filled account page still holds Continue", file=sys.stderr)
        return 1
    # #295: the passwords are hidden until the reveal toggle is used, and a
    # mismatch holds Continue.
    # displayText is what the field draws: dots, or the text itself.
    secret = ACCOUNT["userPassword"]
    hidden = item("accountPassword").property("displayText")
    root.setProperty("showPassword", True)
    shown = (item("accountPassword").property("displayText"),
             item("accountPasswordConfirm").property("displayText"))
    root.setProperty("showPassword", False)
    if hidden == secret or shown != (secret, secret):
        print("FAIL: the reveal toggle does not show the two password "
              "fields, or they are readable without it (#295)", file=sys.stderr)
        return 1
    root.setProperty("userPasswordConfirm", "different")
    if root.property("accountReady"):
        print("FAIL: Continue is live with two different passwords", file=sys.stderr)
        return 1
    root.setProperty("userPasswordConfirm", ACCOUNT["userPasswordConfirm"])

    # The pages the wizard has, from the wizard itself: a new one with no
    # frame fails the run, after the frames are taken.
    with open(os.path.join(REPO, "ui", "installer.qml"), encoding="utf-8") as fh:
        page_names = page_coverage.qml_page_names(fh.read())
    stacks = [obj for obj in root.findChildren(QObject)
              if "StackLayout" in obj.metaObject().className()]
    if len(stacks) != 1 or stacks[0].property("count") != len(page_names):
        print(f"FAIL: pageNames lists {len(page_names)} pages, and the StackLayout holds "
              f"{[s.property('count') for s in stacks]}", file=sys.stderr)
        return 1

    frames, findings, captured = [], [], []
    scaled = text_scale(os.environ.get("TUNA_TEXT_SCALE", "")) > 1
    unusable = []

    def check_layout(name):
        if scaled:
            unusable.extend(f"{name}: {p}" for p in layout_problems(window))
    for name, page, _caption in PAGES:
        root.setProperty("currentPage", page)
        # The tour overlay is independent of the page: open it over the
        # done screen with the leaf that ships slides selected.
        if name == "11-tour":
            root.setProperty("selectedLeaf", TOUR)
            root.setProperty("tourIndex", 0)
            root.setProperty("tourOpen", True)
        else:
            root.setProperty("tourOpen", False)
        # The new screens need their conditions: the flow skips each of
        # them when it has nothing to show, so the frame sets up the state
        # that shows it.
        if name == "01-welcome":
            # Live media: Try and Install now, not the single button.
            root.setProperty("isLive", True)
        if name == "15-rst":
            root.setProperty("intelRst", True)
        if name == "16-wipe":
            disk = dict(probed["disks"][0])
            disk.update({"has_data": True, "free_bytes": 992137445376,
                         "minimal_bytes": 21474836480})
            root.setProperty("selectedDisk", disk)
        if name == "17-prerelease":
            root.setProperty("releaseType", "pre-release")
        if name == "18-eula":
            root.setProperty("eulaInfo", {"present": True,
                "text": "Example Terms of Use.\n\nThese terms govern the trial of this image."})
        if name in ("19-recovery", "21-qr"):
            root.setProperty("installSuccess", True)
            root.setProperty("encType", "tpm2-luks")
            root.setProperty("recoveryKey", RECOVERY_KEY)
            root.setProperty("recoveryQr", qr_grid(RECOVERY_KEY))
            root.setProperty("qrOpen", name == "21-qr")
        if name == "20-handoff":
            # The stubbed `handoff` answers migrate (kept session), through
            # the entry call — the real path, not a property assignment.
            root.setProperty("installSuccess", True)
            root.setProperty("daemonMode", True)
            root.setProperty("handoffMode", "migrate")
            settle(300)
            if not root.property("handoffKeepsRunning"):
                print("  !! the stubbed handoff did not keep the session",
                      file=sys.stderr)
                sys.exit(1)
        if name == "08-progress":
            # Through appendLog(), the function a real install calls — so the
            # bar, the step caption and the log rendering are all the live
            # code path. Assigning installLog directly, as this used to, is
            # how a screen can be "captured" without running any of it.
            for line in fixture_lines():
                QMetaObject.invokeMethod(root, "appendLog",
                                         Q_ARG(QVariant, line))
            # The fill has `Behavior on width { NumberAnimation }`, so it
            # arrives at its final width over a few hundred milliseconds.
            # Grabbing on the usual 300ms settle can catch it part-way and
            # photograph a bar narrower than the install really is.
            settle(700)
        if page == DONE_PAGE:
            root.setProperty("installSuccess", name not in ("13-cancelled", "22-failed"))
        # #299: Cancel asks first. The overlay is over the install page, and
        # the install is not stopped by opening it.
        root.setProperty("cancelOpen", name == "12-cancel-confirm")
        if name == "13-cancelled":
            # fisherman's exit code for a cancelled install, through the
            # function the install Process's exit calls.
            root.setProperty("recoveryKey", "")
            QMetaObject.invokeMethod(root, "installExited", Q_ARG(QVariant, 130))
        if name == "22-failed":
            # A plain failure, through the same function. The QR dialog of
            # the frame before would cover the page.
            root.setProperty("qrOpen", False)
            root.setProperty("recoveryKey", "")
            QMetaObject.invokeMethod(root, "installExited", Q_ARG(QVariant, 1))
        if name == "14-offline":
            # #301: the selected image is not on the media and the check
            # says there is no network.
            # The answer comes from the wizard's own `netcheck` Process
            # (the stub's, replaced here by an offline one), so the frame
            # exercises the check and not a property assignment.
            answer_netcheck(False)
            call("selectLeaf", EDGE)
            settle(600)  # the check's pause, then the stub's answer
        if name == "10-recovery":
            QMetaObject.invokeMethod(root, "appendLog",
                                     Q_ARG(QVariant, RECOVERY_EVENT))
            if not root.property("recoveryKey"):
                print("  !! the recovery_key event did not parse",
                      file=sys.stderr)
                sys.exit(1)
            # The key lives on its own screen now: photograph page 13,
            # reached the way a finished install reaches it.
            root.setProperty("installSuccess", True)
            root.setProperty("encType", "tpm2-luks")
            root.setProperty("currentPage", 13)
        settle(300)
        captured.append(root.property("currentPage"))
        image = window.grabWindow()
        path = os.path.join(out, f"{name}.png")
        image.save(path)
        frames.append(path)
        check_layout(name)

        # The install screen is the one with a progress bar, and a bar that
        # lays out but paints nothing is invisible to the pixel audit. Fail
        # rather than publish a documentation image of a bar that is not
        # there.
        if page == PROGRESS_PAGE and not assert_progress_bar_drawn(window, image):
            sys.exit(1)
        finding = audit(image, name)
        finding["png"] = path
        finding["text"] = " ".join(page_text(window.contentItem()))

        # The account step's purpose is the user block; the confirm screen
        # is where the user checks it before anything is written.
        if name in ("06-account", "07-confirm") and ACCOUNT["username"] not in finding["text"]:
            print(f"  !! the username is not on {name}", file=sys.stderr)
            sys.exit(1)

        # The button that moves the wizard on must be ON the screen. The
        # encryption page used to be taller than the window, and because all
        # pages share one stack, that pushed Back, Continue and the hint bar
        # below the bottom edge on EVERY step: each frame looked fine and
        # none of them could be left with the mouse.
        # With large text a page may scroll; check_layout() holds it to
        # that instead.
        if name in NEXT_BUTTONS and not scaled:
            button = item(NEXT_BUTTONS[name])
            bottom = button.mapToScene(QPointF(0, button.height())).y()
            if not button.isVisible() or bottom > window.height():
                print(f"  !! {NEXT_BUTTONS[name]} is not on the screen on {name} "
                      f"(bottom edge at {bottom:.0f} of {window.height()})",
                      file=sys.stderr)
                sys.exit(1)

        if name == "03-source":
            # A flat list of a full catalog: each row is the breadcrumb
            # (product and channel), never a bare channel name, and the
            # filter box is there.
            if STABLE["breadcrumb"] not in finding["text"] or not item("sourceSearch").isVisible():
                print("  !! the Source step shows no product in its rows, "
                      "or has no filter box (#289)", file=sys.stderr)
                sys.exit(1)
        if name == "12-cancel-confirm":
            if (not item("cancelConfirmButton").isVisible()
                    or root.property("cancelRequested")):
                print("  !! Cancel did not ask first (#299)", file=sys.stderr)
                sys.exit(1)
        if name == "13-cancelled":
            with open(os.path.join(REPO, "installer", "copy-defaults.json"),
                      encoding="utf-8") as fh:
                copy = json.load(fh)
            title = item("doneTitle").property("text")
            if title != copy["done_cancelled_title"] or copy["done_failed_title"] in finding["text"]:
                print(f"  !! exit code 130 shows {title!r}, not the copy line "
                      "done_cancelled_title (#299)", file=sys.stderr)
                sys.exit(1)
            # After a confirmed cancel a killed wrapper (128 + SIGTERM) is a
            # cancelled install too; with no cancel, a failure stays a failure.
            root.setProperty("cancelRequested", True)
            QMetaObject.invokeMethod(root, "installExited", Q_ARG(QVariant, 143))
            cancelled = item("doneTitle").property("text")
            root.setProperty("cancelRequested", False)
            QMetaObject.invokeMethod(root, "installExited", Q_ARG(QVariant, 1))
            failed = item("doneTitle").property("text")
            if cancelled != copy["done_cancelled_title"] or failed != copy["done_failed_title"]:
                print(f"  !! after a confirmed cancel the page reads {cancelled!r}; "
                      f"a plain failure reads {failed!r} (#299)", file=sys.stderr)
                sys.exit(1)
        if name == "22-failed":
            title = item("doneTitle")
            if (not title.isVisible()
                    or title.property("text") not in finding["text"]
                    or root.property("installSuccess") or root.property("installCancelled")):
                print("  !! the failed install page is not on the screen", file=sys.stderr)
                sys.exit(1)
        if name == "14-offline":
            if item("sourceNextButton").property("enabled") or not item("offlineRecheck").isVisible():
                print("  !! offline with an image that needs a download, and "
                      "Continue is live or there is no Recheck (#301)",
                      file=sys.stderr)
                sys.exit(1)
            # An image that is on the media needs no network.
            call("selectLeaf", STABLE)
            settle(600)
            if root.property("netConnected") or not item("sourceNextButton").property("enabled"):
                print("  !! an offline image is held by the network gate",
                      file=sys.stderr)
                sys.exit(1)
            # The network comes back: Recheck lets the download through.
            call("selectLeaf", EDGE)
            answer_netcheck(True)
            call("recheckNetwork")
            settle(600)
            if not item("sourceNextButton").property("enabled"):
                print("  !! Continue stays held after the network came back",
                      file=sys.stderr)
                sys.exit(1)

        # The recovery frame is the one screen where a correct-looking render
        # can still be wrong: the panel can draw without the key in it, and
        # Restart can be live before the acknowledgement. Neither shows up in
        # a pixel histogram.
        if name == "10-recovery":
            key = root.property("recoveryKey")
            if key not in finding["text"]:
                print("  !! the recovery key is not in the rendered text — "
                      "the panel did not draw (#129)", file=sys.stderr)
                sys.exit(1)
            # The key alone is not enough. On the first run of this frame
            # every LABEL was empty -- installer.qml keeps its own copy of
            # the contract defaults and had not been given the recovery
            # keys -- and the check still passed, because the key is set
            # from the event rather than from the copy table. Assert on a
            # contract-sourced string too, or this frame photographs a
            # panel of blank buttons and calls it covered.
            # Read from the canonical contract, not from the QML: that is
            # what makes this catch drift between installer.qml's own copy
            # table and shared/branding/copy-defaults.json.
            # REPO is frontends/niri; the contract lives two levels up.
            contract_path = os.path.join(
                os.path.dirname(os.path.dirname(REPO)),
                "shared", "branding", "copy-defaults.json")
            if not os.path.exists(contract_path):
                print("  .. shared/branding is absent; this tree is checked "
                      "out without the monorepo, so the copy-table check is "
                      "skipped", file=sys.stderr)
                findings.append(finding)
                continue
            with open(contract_path) as fh:
                contract = json.load(fh)
            for key in ("recovery_key_title", "recovery_key_ack",
                        "recovery_key_copy"):
                want = contract[key]
                if want not in finding["text"]:
                    print(f"  !! {key} is not in the rendered text. The copy "
                          "table in installer.qml is a hand-written duplicate "
                          "of copy-defaults.json and nothing enforces it; a "
                          "key added to the contract and not to that table "
                          "renders as an empty string (#129).",
                          file=sys.stderr)
                    sys.exit(1)
            restart = find_item(window.contentItem(), "doneRestartButton")
            if restart is None:
                print("  !! no doneRestartButton in the visual tree",
                      file=sys.stderr)
                sys.exit(1)
            if restart.property("enabled"):
                print("  !! Restart is live before the recovery key was "
                      "acknowledged (#129)", file=sys.stderr)
                sys.exit(1)
        if name == "19-recovery":
            if RECOVERY_KEY not in finding["text"]:
                print("  !! the recovery key is not in the rendered text",
                      file=sys.stderr)
                sys.exit(1)
            cont = find_item(window.contentItem(), "recoveryContinueButton")
            if cont is None or cont.property("enabled"):
                print("  !! Continue is live before the key was acknowledged",
                      file=sys.stderr)
                sys.exit(1)
            qr = find_item(window.contentItem(), "recoveryQrButton")
            if qr is None or not qr.isVisible():
                print("  !! no QR button on the recovery screen",
                      file=sys.stderr)
                sys.exit(1)
        if name == "21-qr":
            if not find_item(window.contentItem(),
                             "recoveryQrOverlay").isVisible():
                print("  !! the QR dialog did not open", file=sys.stderr)
                sys.exit(1)
        if name == "20-handoff":
            for button in ("handoffContinueButton",):
                if not find_item(window.contentItem(), button).isVisible():
                    print(f"  !! no {button} on the handoff screen",
                          file=sys.stderr)
                    sys.exit(1)


        findings.append(finding)

    # Runtime regression for the same portable file-logo contract as every
    # frontend. PNG avoids depending on a platform's optional SVG plugin.
    from PyQt6.QtGui import QColor, QImage
    logo_path = os.path.join(out, "fixture logo #1.png")
    logo = QImage(32, 32, QImage.Format.Format_ARGB32)
    logo.fill(QColor("#13b97d"))
    assert logo.save(logo_path)
    root.setProperty("branding", {
        "name": "Example Fork", "logoKind": "file",
        "logoValue": QUrl.fromLocalFile(os.path.abspath(logo_path)).toString(),
    })
    root.setProperty("recoveryKey", "")
    # The capture fixture leaves ram+cpu unmet so the screenshots show the
    # blocking gate dialog on welcome. Dismiss it here: the grabs below
    # photograph the logo, and the dialog would cover it.
    root.setProperty("gatesAccepted", True)
    # The overlays are page-independent: the main loop above can leave the
    # tour or the QR dialog open, and either would cover the logo the same
    # way.
    root.setProperty("tourOpen", False)
    root.setProperty("qrOpen", False)
    for page, name in [(0, "welcomeBrandingLogo"), (DONE_PAGE, "doneBrandingLogo")]:
        root.setProperty("currentPage", page)
        root.setProperty("installSuccess", True)
        settle(300)
        item = find_item(window.contentItem(), name)
        assert item is not None and item.property("visible"), name + " failed to decode"
        check_layout(name)
        image = window.grabWindow()
        image.save(os.path.join(out, "branding-" + str(page) + ".png"))
        assert any(image.pixelColor(x, y).name() == "#13b97d"
                   for y in range(image.height()) for x in range(image.width())), "logo pixels missing"
    root.setProperty("installSuccess", False)
    settle(100)
    assert not find_item(window.contentItem(), "doneBrandingLogo").property("visible")
    root.setProperty("branding", {"name": "Example Fork", "logoKind": "file",
                                  "logoValue": "file:///nonexistent/branding-logo.png"})
    root.setProperty("currentPage", 0)
    settle(100)
    assert not find_item(window.contentItem(), "welcomeBrandingLogo").property("visible")

    # No frame shows the power dialog.
    root.setProperty("powerOpen", True)
    settle(300)
    check_layout("power dialog")
    root.setProperty("powerOpen", False)

    failures = unusable
    for f in findings:
        print(f"  {f['name']:14s} {f['w']}x{f['h']}  colours {f['colours']:5d}  "
              f"largest-flat {f['flat']*100:5.1f}%  ink {f['ink']*100:5.1f}%")
        page_failures = []
        if f["colours"] < 20:
            page_failures.append(f"{f['name']}: {f['colours']} colours — did not render")
        if f["flat"] > 0.995:
            page_failures.append(f"{f['name']}: {f['flat']*100:.1f}% one flat colour — blank")
        if f["ink"] < 0.002:
            page_failures.append(f"{f['name']}: {f['ink']*100:.2f}% lit pixels — nothing drawn")
        # Same verdict, same thresholds — recorded per page as well, so the
        # parity report can name WHICH screen was blank rather than only how
        # many were.
        f["rendered"] = not page_failures
        failures.extend(page_failures)
    failures.extend(f"{name}: no frame of this page"
                    for name in page_coverage.uncaptured(page_names, captured))

    # Emitted before the failure gate on purpose: a frontend that renders a
    # blank page is exactly the case tunaOS's parity matrix most needs a row
    # for. Bailing out first would leave niri reading "_GPU_" forever, which
    # is how the last crop of defects survived unseen.
    parity_report.write_report(
        out, "niri", findings,
        harness="tests/gui/capture-screens.py (QML via PyQt6, offscreen)")

    if failures:
        for m in failures:
            print(f"FAIL: {m}", file=sys.stderr)
        return 1

    gif = os.path.join(out, "walkthrough.gif")
    capture_fixtures.write_gif(frames, gif)
    print(f"  wrote {len(frames)} screens + {os.path.basename(gif)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
