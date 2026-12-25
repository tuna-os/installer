// The wizard, clicked through from the first screen to the last against the
// mock fishermand (tuna-os/fisherman, fisherman/docs/FISHERMAND.md).
//
// tests/test_daemon.cpp drives the controller. This program drives the real
// QML: the same Wizard.qml and step modules the installer loads, moved only
// by their own buttons. After each click it reads the wizard's step id,
// which is the screen id of shared/flow/screens.yaml and the `page=` of the
// readiness stamp. A walk fails when the wizard lands on a screen that the
// scenario does not reach, or skips one that it does.
//
// The step id is not what a person sees. So each frame that the window
// paints is checked too: the header and the footer must be those of the
// page that takes most of the step area, during a slide as well (#513).
//
// It can install only into a mock: the program starts `fishermand --mock`
// itself, on sockets in a temporary directory, and points the frontend at
// that directory. It never uses a daemon that it did not start. Without a
// mock binary ($FISHERMAND_BIN, <build dir>/fishermand,
// <source dir>/build/fishermand, PATH) it exits 77, which ctest reads as a
// skip.
//
// SPDX-License-Identifier: GPL-3.0-only

#include <QAccessible>
#include <QApplication>
#include <QDir>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QIcon>
#include <QKeyEvent>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQuickItem>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QRegularExpression>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTextStream>
#include <QTimer>

#include <functional>
#include <memory>
#include <utility>

#include "installercontroller.h"
#include "livesession.h"

using namespace Qt::StringLiterals;

namespace
{

QTextStream out(stdout);

void settle(int ms)
{
    QEventLoop loop;
    QTimer::singleShot(ms, &loop, &QEventLoop::quit);
    loop.exec();
}

QString mockBinary()
{
    const QString env = qEnvironmentVariable("FISHERMAND_BIN");
    if (!env.isEmpty())
        return QFileInfo(env).isExecutable() ? env : QString();
    for (const QString &path : {QStringLiteral(WALK_BINARY_DIR "/fishermand"),
                                QStringLiteral(WALK_SOURCE_DIR "/build/fishermand")}) {
        if (QFileInfo(path).isExecutable())
            return path;
    }
    return QStandardPaths::findExecutable(u"fishermand"_s);
}

// The visual tree, which is what "on the screen" means (see capture.cpp).
QQuickItem *findItemByName(QQuickItem *root, const QString &name)
{
    if (!root)
        return nullptr;
    if (root->objectName() == name)
        return root;
    const QList<QQuickItem *> children = root->childItems();
    for (QQuickItem *child : children) {
        if (QQuickItem *found = findItemByName(child, name))
            return found;
    }
    return nullptr;
}

// Visible all the way up: an item of a step that is not on screen has a
// hidden ancestor.
bool onScreen(const QQuickItem *item)
{
    for (const QQuickItem *i = item; i; i = i->parentItem()) {
        if (!i->isVisible())
            return false;
    }
    return true;
}

// The steps in the order of Wizard.qml, each with the name that its header
// must show. Written out here, so that the check does not read the header's
// own source.
struct Step
{
    QString id;
    QString name;
};
const QList<Step> &steps()
{
    static const QList<Step> all{
        {u"requirements"_s, u"Requirements"_s},
        {u"try-or-install"_s, u"Try or Install"_s},
        {u"language"_s, u"Language"_s},
        {u"keyboard"_s, u"Keyboard Layout"_s},
        {u"timezone"_s, u"Time Zone"_s},
        {u"network"_s, u"Network"_s},
        {u"prerelease"_s, u"Disclaimer"_s},
        {u"eula"_s, u"Terms of Use"_s},
        {u"rst"_s, u"Intel RST"_s},
        {u"disk"_s, u"Target Disk"_s},
        {u"wipe-or-free"_s, u"Existing Data"_s},
        {u"encryption"_s, u"Disk Encryption"_s},
        {u"account"_s, u"User Account"_s},
        {u"confirm"_s, u"Confirm Installation"_s},
        {u"install"_s, u"Installing"_s},
        {u"recovery-key"_s, u"Recovery Key"_s},
        {u"handoff"_s, u"Handoff"_s},
        {u"done"_s, u"Finished"_s},
    };
    return all;
}

// One wizard on one mock daemon.
class Walk
{
public:
    Walk(const QString &name, const QString &scenario, const QByteArray &firstBootTool,
         const QString &stepDelay = u"60ms"_s, const QString &osRelease = QString(),
         const QString &eulaFile = QString())
        : m_name(name)
    {
        out << "walk " << name << " (scenario " << scenario << ")\n";
        out.flush();
        if (!m_dir.isValid()) {
            fail(u"no temporary directory"_s);
            return;
        }
        m_mock.setProgram(mockBinary());
        m_mock.setArguments({u"--mock"_s, u"--scenario"_s, scenario, u"--socket-dir"_s, m_dir.path(),
                             // Slow enough by default that the install screen
                             // is on screen before a scripted failure ends
                             // the install.
                             u"--step-delay"_s, stepDelay});
        m_mock.setStandardErrorFile(QProcess::nullDevice());
        m_mock.setStandardOutputFile(QProcess::nullDevice());
        m_mock.start();
        const QString socket = m_dir.filePath(u"io.tunaos.Fisherman"_s);
        for (int i = 0; i < 200 && !QFileInfo::exists(socket); i++)
            settle(25);
        if (!QFileInfo::exists(socket)) {
            fail(u"the mock daemon did not open its sockets"_s);
            return;
        }
        // Only this mock: the directory is this walk's own.
        qputenv("TUNA_INSTALLER_BACKEND", "daemon");
        qputenv("FISHERMAND_SOCKET_DIR", m_dir.path().toLocal8Bit());
        qunsetenv("TUNA_FISHERMAN_SOCKET");
        qunsetenv("BOOTC_INSTALLER_FAKE_PROBE");
        qputenv("TUNA_FIRSTBOOT_TOOL", firstBootTool);
        // A stable release with no terms: no disclaimer and no EULA step.
        // A walk of the disclaimer or the terms names its own fixtures.
        qputenv("TUNA_OS_RELEASE_FILE",
                osRelease.isEmpty() ? QByteArray(WALK_TESTDATA_DIR "/os-release-stable") : osRelease.toLocal8Bit());
        qputenv("TUNA_EULA_FILE", eulaFile.isEmpty() ? QByteArray("/nonexistent/eula.xml") : eulaFile.toLocal8Bit());

        m_engine = std::make_unique<QQmlApplicationEngine>();
        m_engine->loadFromModule("org.tunaos.installer"_L1, "Main"_L1);
        if (m_engine->rootObjects().isEmpty()) {
            fail(u"the QML did not load"_s);
            return;
        }
        m_window = qobject_cast<QQuickWindow *>(m_engine->rootObjects().constFirst());
        m_controller = m_engine->singletonInstance<InstallerController *>(u"org.tunaos.installer"_s,
                                                                         u"InstallerController"_s);
        if (!m_window || !m_controller) {
            fail(u"no window or no controller"_s);
            return;
        }
        if (!m_controller->daemonBackend() || m_controller->daemonUnreachable()) {
            fail(u"the wizard does not talk to the mock: "_s + m_controller->daemonError());
            return;
        }
        // Everything that the frame shows is final here, and the basic render
        // loop paints on this thread.
        QObject::connect(m_window, &QQuickWindow::beforeSynchronizing, m_window, [this] {
            checkPicture(u"in a painted frame"_s);
        }, Qt::DirectConnection);
        m_window->resize(1000, 700);
        m_window->show();
        settle(700);
        m_seen << step();
    }

    ~Walk()
    {
        m_engine.reset();
        m_mock.terminate();
        if (!m_mock.waitForFinished(5000))
            m_mock.kill();
        m_mock.waitForFinished(5000);
    }

    bool ok() const { return m_ok; }
    InstallerController *controller() const { return m_controller; }
    QString step() const { return m_window ? m_window->property("currentStepId").toString() : QString(); }
    QQuickItem *item(const QString &name) const
    {
        return m_window ? findItemByName(m_window->contentItem(), name) : nullptr;
    }

    void fail(const QString &why)
    {
        if (m_ok) {
            out << "  FAIL (" << m_name << ", on " << step() << "): " << why << "\n";
            if (m_controller) {
                out << "    problems: hostname [" << m_controller->hostnameProblem() << "] encryption ["
                    << m_controller->encryptionProblem() << "] user [" << m_controller->usernameProblem()
                    << "] region [" << m_controller->regionProblem() << "]\n";
            }
        }
        m_ok = false;
    }

    void expect(bool condition, const QString &what)
    {
        if (m_ok && !condition)
            fail(what);
    }

    // The wizard is on `want` (at once, or within `ms`), and the slide is over.
    void at(const QString &want, int ms = 5000)
    {
        if (!m_ok)
            return;
        for (int waited = 0; step() != want && waited < ms; waited += 50)
            settle(50);
        if (step() != want) {
            fail(u"expected the %1 screen"_s.arg(want));
            return;
        }
        if (m_seen.isEmpty() || m_seen.last() != want)
            m_seen << want;
        settle(900);
        checkSettled(want);
        shot(want);
    }

    // The pages of the step area that are visible: index and left edge.
    QList<std::pair<int, qreal>> visiblePages() const
    {
        QList<std::pair<int, qreal>> pages;
        const QQuickItem *area = item(u"stepsContainer"_s);
        if (!area)
            return pages;
        const QList<QQuickItem *> children = area->childItems();
        for (const QQuickItem *page : children) {
            const QVariant index = page->property("index");
            if (index.isValid() && page->isVisible())
                pages << std::pair(index.toInt(), page->mapToItem(area, QPointF(0, 0)).x());
        }
        return pages;
    }

    // The header names the page that takes most of the step area, and the
    // footer has that page's button. True of each frame, so a picture never
    // shows one step under the name of another, however long a slide takes.
    void checkPicture(const QString &when)
    {
        if (!m_ok)
            return;
        const QQuickItem *area = item(u"stepsContainer"_s);
        int index = -1;
        for (const auto &[page, x] : visiblePages()) {
            if (qAbs(x) < area->width() / 2)
                index = page;
        }
        if (index < 0)
            return; // before the first layout, or two halves
        const Step &onPage = steps().at(index);
        m_checked++;
        expect(counter().endsWith(u" · "_s + onPage.name),
               u"%1 the page is %2 and the header is \"%3\""_s.arg(when, onPage.id, counter()));
        const QQuickItem *button = item(u"nextButton"_s);
        if (m_ok && button && onScreen(button)) {
            const QString text = button->property("text").toString();
            const QString want = onPage.id == u"confirm"_s ? m_controller->text(u"confirm_button"_s)
                : onPage.id == u"done"_s                   ? u"Close"_s
                                                           : u"Next"_s;
            expect(text == want,
                   u"%1 the page is %2 and the footer button is \"%3\""_s.arg(when, onPage.id, text));
        }
        // The heading fades in, but never with the words of another step.
        const QQuickItem *heading = item(u"stepHeading"_s);
        if (m_ok && heading && onScreen(heading)) {
            const QString text = heading->property("text").toString();
            const QString want = onPage.id == u"confirm"_s ? m_controller->text(u"confirm_title"_s) : onPage.name;
            expect(text == want, u"%1 the page is %2 and the heading is \"%3\""_s.arg(when, onPage.id, text));
        }
    }

    // No slide runs: one page, the wizard's current one, fills the step area.
    void checkSettled(const QString &want)
    {
        if (!m_ok || step() != want)
            return; // the install step can be over by now
        const auto pages = visiblePages();
        expect(pages.size() == 1, u"%1 pages are visible after the slide to %2"_s.arg(pages.size()).arg(want));
        if (!m_ok)
            return;
        const auto [index, x] = pages.constFirst();
        expect(steps().at(index).id == want, u"the page is %1 and not %2"_s.arg(steps().at(index).id, want));
        expect(qFuzzyIsNull(x), u"the page of %1 is %2 px off"_s.arg(want).arg(x));
        checkPicture(u"after the slide"_s);
    }

    // A picture of the screen, with TUNA_WALK_SHOTS set to a directory.
    void shot(const QString &what)
    {
        const QString dir = qEnvironmentVariable("TUNA_WALK_SHOTS");
        if (dir.isEmpty() || !m_window)
            return;
        QDir().mkpath(dir);
        m_window->grabWindow().save(u"%1/%2-%3-%4.png"_s.arg(dir, m_name).arg(++m_shots, 2, 10, '0'_L1).arg(what));
    }

    // The counter of the header, "Step 3 of 9 · Keyboard Layout".
    QString counter() const
    {
        const QQuickItem *label = item(u"stepCounter"_s);
        return label ? label->property("text").toString() : QString();
    }

    // A screen reader must hear what a password field is for, not what is
    // in it.
    QString passwordName(const QString &name) const
    {
        QList<QQuickItem *> todo{item(name)};
        while (!todo.isEmpty()) {
            QQuickItem *i = todo.takeFirst();
            if (!i)
                continue;
            if (i->inherits("QQuickTextInput")) {
                QAccessibleInterface *a = QAccessible::queryAccessibleInterface(i);
                return a ? a->text(QAccessible::Name) : QString();
            }
            todo << i->childItems();
        }
        return {};
    }

    // No node of a password delegate, the delegate included, has the
    // password as its name or description. The delegate is a button, and
    // its text is the password.
    bool namesThePassword(const QString &name, const QString &secret) const
    {
        QList<QQuickItem *> todo{item(name)};
        while (!todo.isEmpty()) {
            QQuickItem *i = todo.takeFirst();
            if (!i)
                continue;
            if (QAccessibleInterface *a = QAccessible::queryAccessibleInterface(i)) {
                if (a->text(QAccessible::Name).contains(secret) || a->text(QAccessible::Description).contains(secret))
                    return true;
            }
            todo << i->childItems();
        }
        return false;
    }

    // A click the way a person's click reaches a button: only on a button
    // that is on screen and enabled.
    void click(const QString &name)
    {
        if (!m_ok)
            return;
        QQuickItem *button = item(name);
        if (!button || !onScreen(button)) {
            fail(u"no %1 on screen"_s.arg(name));
            return;
        }
        if (!button->isEnabled()) {
            fail(u"%1 is not enabled"_s.arg(name));
            return;
        }
        // The same press that a screen reader (AT-SPI) and the installer
        // tests of the images send.
        QAccessibleInterface *a = QAccessible::queryAccessibleInterface(button);
        if (!a || !a->actionInterface()) {
            fail(u"%1 has no accessible press"_s.arg(name));
            return;
        }
        a->actionInterface()->doAction(QAccessibleActionInterface::pressAction());
        // Before the slide has moved: this is what a slow machine shows.
        checkPicture(u"right after a press on %1"_s.arg(name));
        settle(100);
    }

    bool enabled(const QString &name) const
    {
        const QQuickItem *button = item(name);
        return button && onScreen(button) && button->isEnabled();
    }

    bool shown(const QString &name) const
    {
        const QQuickItem *i = item(name);
        return i && onScreen(i);
    }

    // The text that the item draws, or nothing when it is not on screen.
    QString shownText(const QString &name) const
    {
        const QQuickItem *i = item(name);
        return i && onScreen(i) ? i->property("text").toString() : QString();
    }

    // Whether any item on the screen draws `text`, for an item that has no
    // object name.
    bool showsText(const QString &text) const
    {
        QList<QQuickItem *> todo;
        if (m_window)
            todo << m_window->contentItem();
        while (!todo.isEmpty()) {
            const QQuickItem *i = todo.takeFirst();
            if (!i->isVisible())
                continue;
            if (i->property("text").toString().contains(text))
                return true;
            todo << i->childItems();
        }
        return false;
    }

    // Tick a box with the Space key. "toggled" comes only from a person's
    // input, so this also covers the box's own handler.
    void tick(const QString &name)
    {
        if (!m_ok)
            return;
        if (!enabled(name)) {
            fail(u"no enabled %1 on screen"_s.arg(name));
            return;
        }
        item(name)->forceActiveFocus(Qt::TabFocusReason);
        QKeyEvent press(QEvent::KeyPress, Qt::Key_Space, Qt::NoModifier, u" "_s);
        QCoreApplication::sendEvent(m_window, &press);
        QKeyEvent release(QEvent::KeyRelease, Qt::Key_Space, Qt::NoModifier, u" "_s);
        QCoreApplication::sendEvent(m_window, &release);
        settle(200);
    }

    void next(const QString &want)
    {
        click(u"nextButton"_s);
        at(want);
    }

    // Next on the step before confirm, pressed twice as in a double click.
    // The button is already Install at the second press, and it must not
    // start anything. Nothing settles between the presses.
    void doublePressToConfirm()
    {
        if (!m_ok)
            return;
        if (!enabled(u"nextButton"_s)) {
            fail(u"Next is not live before confirm"_s);
            return;
        }
        QQuickItem *button = item(u"nextButton"_s);
        QMetaObject::invokeMethod(button, "clicked");
        expect(step() == u"confirm"_s, u"Next did not go to confirm at once"_s);
        expect(!enabled(u"nextButton"_s), u"Install is live at once when the wizard comes to confirm"_s);
        // The handler has its own guard: this signal does not look at
        // "enabled".
        if (m_ok)
            QMetaObject::invokeMethod(button, "clicked");
        expect(m_ok && !m_controller->installing() && step() == u"confirm"_s,
               u"the second press of a double click started the install"_s);
        at(u"confirm"_s);
        expect(enabled(u"nextButton"_s), u"Install stays held on the confirm screen"_s);
    }

    // The row that applies is in view, with its check mark.
    void checkedRowInView()
    {
        if (!m_ok)
            return;
        const QQuickItem *list = findItemByName(item(u"keyboardPicker"_s), u"pickerList"_s);
        const QQuickItem *row = list ? list->property("currentItem").value<QQuickItem *>() : nullptr;
        const qreal y = row ? row->mapToItem(list, QPointF(0, 0)).y() : -1;
        expect(row && row->property("current").toBool() && y >= 0 && y + row->height() <= list->height() + 1,
               u"the current keyboard layout is not in view: its row is at %1 of %2"_s.arg(y).arg(list ? list->height() : -1));
    }

    // From the first screen to the disk list of a live medium with a stable
    // release and no terms: the network, disclaimer and terms steps skip.
    // `between` takes the screens before the disk list (prerelease, eula).
    // Next is clicked first, so it starts with at(), and it stops on its last
    // screen. It returns false when there is no way on to the disk list.
    void toDisk(bool rst = false, bool network = false,
                const std::function<bool()> &between = {})
    {
        at(u"try-or-install"_s);
        // The network step shows only off live media (needsNetwork), and
        // there is no session to try there: the Try button is live-only.
        expect(shown(u"tryButton"_s) == !network,
               network ? u"installed-medium start offers Try"_s : u"live media has no Try button"_s);
        expect(!shown(u"nextButton"_s), u"try-or-install shows the shared Next button"_s);
        expect(counter().startsWith(u"Step 1 of "_s), u"the first step is not step 1: "_s + counter());
        click(u"installNowButton"_s);
        at(u"language"_s);
        next(u"keyboard"_s);
        expect(counter().startsWith(u"Step 3 of "_s), u"the third step is not step 3: "_s + counter());
        // What has the check mark is what the install sends. On live media
        // that is the layout of the session (main()), and elsewhere "Keep the
        // image's setting" (#651).
        if (m_ok) {
            const QQuickItem *picker = item(u"keyboardPicker"_s);
            const QString seeded = network ? QString() : u"gb"_s;
            const QString sent = m_controller->daemonTarget().value(u"keymap"_s).toString();
            expect(picker && picker->property("currentId").toString() == seeded && sent == seeded
                       && m_controller->keyboardChosen() == !seeded.isEmpty(),
                   u"the checked layout is not the session's: %1 is checked and %2 is sent"_s.arg(
                       picker ? picker->property("currentId").toString() : QString(), sent));
            checkedRowInView();
            m_controller->setKeyboardLayout(u"de"_s);
            settle(50);
            expect(picker && picker->property("currentId").toString() == u"de"_s && m_controller->keyboardChosen(),
                   u"a picked layout is not the checked one"_s);
            m_controller->setKeyboardLayout(QString());
            settle(50);
            expect(picker && picker->property("currentId").toString().isEmpty() && !m_controller->keyboardChosen()
                       && !m_controller->daemonTarget().contains(u"keymap"_s),
                   u"\"Keep the image's setting\" still sends a layout"_s);
        }
        next(u"timezone"_s);
        // Back goes to the screen before, and Next comes here again. The
        // step opens at the row that applies now.
        click(u"backButton"_s);
        at(u"keyboard"_s);
        checkedRowInView();
        next(u"timezone"_s);
        if (network) {
            next(u"network"_s);
            expect(shown(u"networkHeading"_s), u"the network screen has no heading"_s);
            expect(shown(u"networkRecheckButton"_s), u"the network screen has no Recheck button"_s);
            expect(shown(u"networkSettingsButton"_s), u"the network screen has no network settings button"_s);
            // The check is off, so the host counts as online and Next is live.
            for (int waited = 0; m_ok && !enabled(u"nextButton"_s) && waited < 5000; waited += 50)
                settle(50);
            expect(enabled(u"nextButton"_s), u"Next is held on the network screen with a connection"_s);
        }
        if (between) {
            click(u"nextButton"_s);
            if (!between())
                return;
        }
        if (rst) {
            next(u"rst"_s);
            expect(shown(u"rstPowerOffButton"_s), u"the RST screen has no Power off"_s);
        }
        next(u"disk"_s);
        // A disk row says which disk it is to a screen reader: its path is
        // in its accessible text, not only in a label beside it.
        if (m_ok) {
            // The rst walk reaches the page before its list fills.
            if (QQuickItem *row = item(u"diskRow"_s)) {
                QAccessibleInterface *a = QAccessible::queryAccessibleInterface(row);
                const QString said = a ? a->text(QAccessible::Name) + u' ' + a->text(QAccessible::Description) : QString();
                expect(said.contains(u"/dev/"_s), u"a disk row does not name its path: \"%1\""_s.arg(said));
            } else if (!rst) {
                fail(u"no disk row on the disk page"_s);
            }
        }
    }

    void account()
    {
        if (!m_ok)
            return;
        expect(!enabled(u"nextButton"_s), u"Next is live before the account is typed"_s);
        m_controller->setUsername(u"alex"_s);
        m_controller->setUserPassword(u"account password 42"_s);
        if (QQuickItem *confirm = item(u"accountPasswordConfirm"_s))
            confirm->setProperty("text", u"account password 42"_s);
        settle(600);
        expect(passwordName(u"accountPassword"_s) == u"Password"_s,
               u"the password field is named \"%1\""_s.arg(passwordName(u"accountPassword"_s)));
        expect(passwordName(u"accountPasswordConfirm"_s) == u"Confirm password"_s,
               u"the confirmation field has another name"_s);
        expect(!namesThePassword(u"accountPassword"_s, u"account password 42"_s)
                   && !namesThePassword(u"accountPasswordConfirm"_s, u"account password 42"_s),
               u"a node of a password field has the password as its name"_s);
        shot(u"account-typed"_s);
    }

    // The encryption step of a computer with no TPM.
    void passphrase()
    {
        expect(shown(u"encryptionNoTpm"_s), u"the encryption screen does not say why it asks"_s);
        expect(!enabled(u"nextButton"_s), u"Next is live with no passphrase"_s);
        if (m_ok) {
            if (QQuickItem *field = item(u"encryptionPassphrase"_s))
                field->setProperty("text", u"correct horse battery staple"_s);
            if (QQuickItem *field = item(u"encryptionPassphraseConfirm"_s))
                field->setProperty("text", u"correct horse battery"_s);
            settle(700);
        }
        expect(!enabled(u"nextButton"_s), u"Next is live while the two passphrases differ"_s);
        if (m_ok) {
            if (QQuickItem *field = item(u"encryptionPassphraseConfirm"_s))
                field->setProperty("text", u"correct horse battery staple"_s);
            settle(900);
        }
    }

    // Install on the confirm screen, then the wizard moves by itself.
    void install(const QString &after)
    {
        expect(step() == u"confirm"_s, u"Install is pressed off the confirm screen"_s);
        expect(!m_controller->installing(), u"an install runs before Install was pressed"_s);
        click(u"nextButton"_s);
        // The step id changes with the click, before the slide: checked at
        // once, because a scripted failure can end the install in less
        // time than a slide takes.
        if (m_ok && step() != u"install"_s) {
            fail(u"Install did not open the install screen"_s);
            return;
        }
        m_seen << u"install"_s;
        // The header follows the page, which slides in.
        for (int waited = 0; m_ok && !counter().endsWith(u" · Installing"_s) && waited < 5000; waited += 10)
            settle(10);
        // The key, the handoff and the result come after it, and are counted.
        expect(!counter().section(u' ', 1, 1).isEmpty()
                   && counter().section(u' ', 1, 1).toInt() + 3 == counter().section(u' ', 3, 3).toInt(),
               u"the install step does not count the steps after it: "_s + counter());
        expect(!shown(u"backButton"_s), u"Back is offered during the install"_s);
        expect(!shown(u"nextButton"_s), u"Next is offered during the install"_s);
        if (qEnvironmentVariableIsSet("TUNA_WALK_SHOTS")) {
            settle(900);
            shot(u"install"_s);
        }
        if (after != u"install"_s)
            at(after, 60000);
        else
            settle(900);
    }

    void recoveryKey()
    {
        if (!m_ok)
            return;
        static const QRegularExpression shape(u"^[a-z]{6,10}(-[a-z]{6,10}){7}$"_s);
        // The daemon makes the key after the install: wait for it.
        for (int waited = 0; m_controller->recoveryBusy() && waited < 15000; waited += 50)
            settle(50);
        settle(100);
        const QQuickItem *label = item(u"recoveryKeyLabel"_s);
        expect(label && shape.match(label->property("text").toString()).hasMatch(),
               u"the recovery key label does not hold a key of the contract's shape"_s);
        expect(shown(u"recoveryQrButton"_s) && enabled(u"recoveryQrButton"_s), u"no QR button"_s);
        expect(!enabled(u"recoveryDoneButton"_s), u"Done is live before the key was acknowledged"_s);
        expect(!shown(u"backButton"_s) && !shown(u"nextButton"_s), u"Back or Next on the recovery-key screen"_s);
        m_controller->setRecoveryAck(true);
        settle(100);
        click(u"recoveryDoneButton"_s);
        // The enrolment does not block: wait for the daemon's answer.
        for (int waited = 0; m_ok && m_controller->recoveryBusy() && waited < 15000; waited += 50)
            settle(50);
        expect(m_controller->recoveryEnrolled(), u"Done did not enrol the recovery key"_s);
    }

    bool finish(const QStringList &want)
    {
        if (m_ok && m_seen != want)
            fail(u"the screens were\n      %1\n    and not\n      %2"_s.arg(m_seen.join(u" > "_s), want.join(u" > "_s)));
        // Not a check that never ran.
        expect(m_checked > m_seen.size(), u"no painted frame was checked"_s);
        if (m_ok)
            out << "  ok: " << m_seen.join(u" > "_s) << " (" << m_checked << " pictures checked)\n";
        out.flush();
        return m_ok;
    }

private:
    QString m_name;
    QTemporaryDir m_dir;
    QProcess m_mock;
    std::unique_ptr<QQmlApplicationEngine> m_engine;
    QQuickWindow *m_window = nullptr;
    InstallerController *m_controller = nullptr;
    QStringList m_seen;
    bool m_ok = true;
    int m_shots = 0;
    int m_checked = 0;
};

// happy: an empty disk and a TPM 2.0. No wipe-or-free and no encryption
// step. The key, the handoff with a restart.
bool walkHappy()
{
    Walk w(u"happy"_s, u"happy"_s, "none");
    w.toDisk();
    w.expect(!w.enabled(u"nextButton"_s), u"Next is live before a disk was picked"_s);
    w.expect(w.shown(u"tooSmallDisks"_s), u"the disk that is too small is not listed"_s);
    if (w.ok())
        w.controller()->setDisk(u"/dev/nvme0n1"_s);
    settle(200);
    w.next(u"account"_s);
    w.account();
    w.next(u"confirm"_s);
    w.install(u"recovery-key"_s);
    w.expect(w.ok() && w.controller()->succeeded(), u"the install did not succeed"_s);
    w.recoveryKey();
    w.at(u"handoff"_s);
    w.expect(w.ok() && w.controller()->handoffMode() == u"reboot"_s, u"the handoff mode is not reboot"_s);
    w.click(u"handoffContinueButton"_s);
    for (int waited = 0; w.ok() && w.controller()->handoffState() != u"started"_s && waited < 15000; waited += 50)
        settle(50);
    settle(300);
    w.expect(w.ok() && w.controller()->handoffState() == u"started"_s, u"Continue did not start the handoff"_s);
    // A restart is on its way: the screen stays and says so.
    w.expect(w.step() == u"handoff"_s, u"the wizard left the handoff screen during a restart"_s);
    w.expect(w.shown(u"handoffStarted"_s), u"the handoff screen does not say that the restart started"_s);
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"disk"_s, u"account"_s, u"confirm"_s, u"install"_s, u"recovery-key"_s, u"handoff"_s});
}

// handoff-migrate on a medium that names a first-boot tool: no account step, and
// after Continue the session goes on, so the wizard shows the done screen.
bool walkMigrate()
{
    // gnome-initial-setup, not plasma-setup: the wizard checks a claim of
    // plasma-setup against the unit, and the build host has none.
    Walk w(u"migrate"_s, u"handoff-migrate"_s, "gnome-initial-setup");
    w.toDisk();
    if (w.ok())
        w.controller()->setDisk(u"/dev/nvme0n1"_s);
    settle(200);
    // No account step: this is a jump over it, with no slide.
    w.doublePressToConfirm();
    w.expect(w.shown(u"confirmFirstBoot"_s), u"confirm does not say that the first-boot tool makes the user"_s);
    w.install(u"recovery-key"_s);
    w.recoveryKey();
    w.at(u"handoff"_s);
    w.expect(w.ok() && w.controller()->handoffMode() == u"migrate"_s, u"the handoff mode is not migrate"_s);
    w.expect(w.shown(u"handoffFirstBoot"_s), u"handoff does not say that the first-boot tool asks for the user"_s);
    w.click(u"handoffContinueButton"_s);
    w.at(u"done"_s);
    w.expect(w.ok() && w.controller()->sessionKeepsRunning(), u"the session does not keep running after a migrate"_s);
    w.expect(!w.shown(u"doneRestartButton"_s), u"done offers a restart after a migrate"_s);
    w.expect(!w.shown(u"doneRetryButton"_s), u"done offers Try again after a good install"_s);
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"disk"_s, u"confirm"_s, u"install"_s, u"recovery-key"_s, u"handoff"_s, u"done"_s});
}

// handoff-soft-reboot: the page says the desktop restarts, not the computer
// and not a migrate. The text is read from the rendered items.
bool walkSoftReboot()
{
    Walk w(u"soft-reboot"_s, u"handoff-soft-reboot"_s, "none");
    w.toDisk();
    if (w.ok())
        w.controller()->setDisk(u"/dev/nvme0n1"_s);
    settle(200);
    w.next(u"account"_s);
    w.account();
    w.next(u"confirm"_s);
    w.install(u"recovery-key"_s);
    w.recoveryKey();
    w.at(u"handoff"_s);
    w.expect(w.ok() && w.controller()->handoffMode() == u"soft_reboot"_s, u"the handoff mode is not soft_reboot"_s);
    const QQuickItem *heading = w.item(u"handoffHeading"_s);
    const QQuickItem *body = w.item(u"handoffBody"_s);
    const QString headingText = heading ? heading->property("text").toString() : QString();
    const QString bodyText = body ? body->property("text").toString() : QString();
    w.expect(headingText == u"Restart into the installed system"_s, u"the soft_reboot heading reads: "_s + headingText);
    w.expect(bodyText.startsWith(u"The desktop restarts into the installed system."_s),
             u"the soft_reboot body reads: "_s + bodyText);
    // Not the full-reboot copy a mismatched spelling would show.
    w.expect(headingText != u"Restart the computer"_s, u"the soft_reboot heading is the reboot copy"_s);
    w.expect(!bodyText.startsWith(u"The computer restarts into the installed system."_s),
             u"the soft_reboot body is the reboot copy"_s);
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"disk"_s, u"account"_s, u"confirm"_s, u"install"_s, u"recovery-key"_s, u"handoff"_s});
}

// existing-data and no-tpm: the wipe-or-free choice, the passphrase, and
// Not now on the handoff.
bool walkExistingDataNoTpm()
{
    Walk w(u"existing-data"_s, u"existing-data,no-tpm"_s, "none");
    w.toDisk();
    if (w.ok())
        w.controller()->setDisk(u"/dev/nvme0n1"_s);
    settle(200);
    w.next(u"wipe-or-free"_s);
    w.expect(!w.shown(u"nextButton"_s), u"wipe-or-free shows the shared Next button"_s);
    w.expect(w.shown(u"eraseDiskButton"_s), u"wipe-or-free has no erase choice"_s);
    w.click(u"freeSpaceButton"_s);
    w.at(u"encryption"_s);
    w.passphrase();
    w.next(u"account"_s);
    w.account();
    w.next(u"confirm"_s);
    w.expect(w.shown(u"confirmKeepsData"_s), u"confirm does not say that the data stays"_s);
    w.expect(!w.shown(u"confirmWarning"_s), u"confirm says that a free-space install erases the disk"_s);
    w.expect(w.ok() && w.controller()->daemonConfig().value(u"installMode"_s).toString() == u"free_space"_s,
             u"the install mode is not free_space"_s);
    w.install(u"recovery-key"_s);
    w.recoveryKey();
    w.at(u"handoff"_s);
    w.click(u"handoffNotNowButton"_s);
    w.at(u"done"_s);
    w.expect(w.ok() && w.controller()->handoffState().isEmpty(), u"Not now started a handoff"_s);
    w.expect(w.shown(u"doneRestartButton"_s), u"done has no restart after Not now"_s);
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"disk"_s, u"wipe-or-free"_s, u"encryption"_s, u"account"_s, u"confirm"_s, u"install"_s,
                     u"recovery-key"_s, u"handoff"_s, u"done"_s});
}

// no-tpm: an empty disk, so the wizard jumps over wipe-or-free to the
// encryption step and slides from there (#513). The header counts each page
// once, on the way to confirm, back to encryption and on again.
bool walkNoTpm()
{
    Walk w(u"no-tpm"_s, u"no-tpm"_s, "none");
    w.toDisk();
    if (w.ok())
        w.controller()->setDisk(u"/dev/nvme0n1"_s);
    settle(200);
    const auto counts = [&w](int position, const QString &name) {
        w.expect(w.counter() == u"Step %1 of 12 · %2"_s.arg(position).arg(name),
                 u"the header of step %1 is \"%2\""_s.arg(position).arg(w.counter()));
    };
    counts(5, u"Target Disk"_s);
    w.next(u"encryption"_s);
    counts(6, u"Disk Encryption"_s);
    w.passphrase();
    w.next(u"account"_s);
    counts(7, u"User Account"_s);
    w.account();
    w.next(u"confirm"_s);
    counts(8, u"Confirm Installation"_s);
    w.click(u"backButton"_s);
    w.at(u"account"_s);
    counts(7, u"User Account"_s);
    w.click(u"backButton"_s);
    w.at(u"encryption"_s);
    counts(6, u"Disk Encryption"_s);
    // Back over the skipped step is a jump too.
    w.click(u"backButton"_s);
    w.at(u"disk"_s);
    counts(5, u"Target Disk"_s);
    w.next(u"encryption"_s);
    w.next(u"account"_s);
    w.next(u"confirm"_s);
    counts(8, u"Confirm Installation"_s);
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"disk"_s, u"encryption"_s, u"account"_s, u"confirm"_s, u"account"_s, u"encryption"_s, u"disk"_s,
                     u"encryption"_s, u"account"_s, u"confirm"_s});
}

// inhibitor: the daemon refuses the restart with a bare error name. The
// handoff and the done screen say it in words.
bool walkInhibitor()
{
    Walk w(u"inhibitor"_s, u"inhibitor"_s, "none");
    w.toDisk();
    if (w.ok())
        w.controller()->setDisk(u"/dev/nvme0n1"_s);
    settle(200);
    w.next(u"account"_s);
    w.account();
    // The next step in the list: this one slides.
    w.doublePressToConfirm();
    w.install(u"recovery-key"_s);
    w.recoveryKey();
    w.at(u"handoff"_s);
    const QString plain = u"The computer cannot restart now. Try again, or close other programs first."_s;
    const auto refused = [&w, &plain](const QString &message) {
        for (int waited = 0; w.ok() && w.controller()->shutdownBusy() && waited < 15000; waited += 50)
            settle(50);
        settle(300);
        w.expect(w.ok() && w.controller()->shutdownError().startsWith(u"io.systemd."_s),
                 u"the mock did not refuse the restart with an error name"_s);
        w.expect(w.shownText(message) == plain, u"%1 reads: %2"_s.arg(message, w.shownText(message)));
    };
    if (w.ok())
        w.controller()->reboot();
    refused(u"handoffShutdownError"_s);
    w.click(u"handoffNotNowButton"_s);
    w.at(u"done"_s);
    w.click(u"doneRestartButton"_s);
    refused(u"doneShutdownError"_s);
    // Also in a Flatpak: nobody can guess the path there.
    w.expect(w.ok() && !w.controller()->logPath().isEmpty() && w.shown(u"doneLogPath"_s),
             u"the done screen does not show the log path"_s);
    w.expect(w.shown(u"copyLogButton"_s), u"the done screen has no Copy install log"_s);
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"disk"_s, u"account"_s, u"confirm"_s, u"install"_s, u"recovery-key"_s, u"handoff"_s, u"done"_s});
}

// device-lost and repart-error: from the install straight to the done
// screen, no key and no handoff, and Try again goes to the disk list.
bool walkFailure(const QString &scenario, const QString &reason)
{
    Walk w(scenario, scenario, "none");
    w.toDisk();
    if (w.ok())
        w.controller()->setDisk(u"/dev/nvme0n1"_s);
    settle(200);
    w.next(u"account"_s);
    w.account();
    w.next(u"confirm"_s);
    w.install(u"done"_s);
    w.expect(w.ok() && !w.controller()->succeeded() && !w.controller()->cancelled(), u"the install did not fail"_s);
    w.expect(w.ok() && w.controller()->failureReason() == reason, u"the failure reason is not %1"_s.arg(reason));
    const QQuickItem *heading = w.item(u"doneHeading"_s);
    w.expect(w.ok() && heading && heading->property("text").toString() == w.controller()->text(u"done_failed_title"_s),
             u"the done screen does not show the failure heading"_s);
    w.expect(!w.shown(u"doneRestartButton"_s), u"the failure screen offers a restart"_s);
    w.click(u"doneRetryButton"_s);
    w.at(u"disk"_s);
    w.expect(w.ok() && !w.controller()->installFinishedFlag(), u"Try again kept the old result"_s);
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"disk"_s, u"account"_s, u"confirm"_s, u"install"_s, u"done"_s, u"disk"_s});
}

// cancel: Cancel asks first, the confirmed cancel ends on the cancelled
// done screen.
bool walkCancel()
{
    Walk w(u"cancel"_s, u"cancel"_s, "none", u"5ms"_s);
    w.toDisk();
    if (w.ok())
        w.controller()->setDisk(u"/dev/nvme0n1"_s);
    settle(200);
    w.next(u"account"_s);
    w.account();
    w.next(u"confirm"_s);
    w.install(u"install"_s);
    // The mock waits in install_os until Cancel.
    for (int waited = 0; w.ok() && w.controller()->installStep() < 5 && waited < 30000; waited += 50)
        settle(50);
    settle(500);
    w.expect(w.ok() && w.controller()->installing(), u"the install ended before Cancel"_s);
    w.click(u"cancelInstallButton"_s);
    settle(500);
    w.expect(w.ok() && w.controller()->installing(), u"one click on Cancel stopped the install"_s);
    QObject *stop = nullptr;
    if (QQuickItem *cancel = w.item(u"cancelInstallButton"_s)) {
        for (QObject *o = cancel; o && !stop; o = o->parent())
            stop = o->findChild<QObject *>(u"cancelConfirmStop"_s);
    }
    w.expect(stop != nullptr, u"the cancel question has no Stop action"_s);
    if (w.ok() && stop)
        QMetaObject::invokeMethod(stop, "trigger");
    w.at(u"done"_s, 60000);
    w.expect(w.ok() && w.controller()->cancelled(), u"the install was not cancelled"_s);
    const QQuickItem *heading = w.item(u"doneHeading"_s);
    w.expect(w.ok() && heading
                 && heading->property("text").toString() == w.controller()->text(u"done_cancelled_title"_s),
             u"the done screen does not show the cancelled heading"_s);
    w.expect(w.shown(u"doneRetryButton"_s), u"the cancelled screen has no Try again"_s);
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"disk"_s, u"account"_s, u"confirm"_s, u"install"_s, u"done"_s});
}

// rst: the warning before the disk list. It does not block: Next goes on,
// and the disk list has no disk to pick.
bool walkRst()
{
    Walk w(u"rst"_s, u"rst"_s, "none");
    w.toDisk(true);
    w.expect(!w.enabled(u"nextButton"_s), u"Next is live with no disk to pick"_s);
    w.expect(w.shown(u"diskRescanButton"_s) && w.shown(u"diskPowerOffButton"_s),
             u"the empty disk list offers no rescan or power off"_s);
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"rst"_s, u"disk"_s});
}

// prerelease and eula: an experiment os-release and an image that ships
// terms. The disclaimer is informational and shows the EXPERIMENT text. The
// terms hold Next until the box is ticked. Both come after the time zone and
// before the disk list (shared/flow/screens.yaml).
bool walkTerms()
{
    Walk w(u"terms"_s, u"happy"_s, "none", u"60ms"_s, QStringLiteral(WALK_TESTDATA_DIR "/os-release-experiment"),
           QStringLiteral(WALK_TESTDATA_DIR "/eula-agreement.xml"));
    w.toDisk(false, false, [&w]() {
        w.at(u"prerelease"_s);
        w.expect(w.shown(u"prereleaseHeading"_s), u"the disclaimer screen has no heading"_s);
        // The experiment's own text, not the generic pre-release one.
        w.expect(w.shownText(u"prereleaseBody"_s).contains(u"is an experiment"_s),
                 u"the disclaimer does not show the EXPERIMENT text"_s);
        w.expect(w.enabled(u"nextButton"_s), u"Next is held on the disclaimer"_s);
        w.next(u"eula"_s);
        w.expect(w.shown(u"eulaHeading"_s), u"the eula screen has no heading"_s);
        w.expect(w.showsText(u"Do not use this experiment for anything important."_s),
                 u"the eula screen does not show the terms"_s);
        w.expect(!w.shown(u"eulaPowerOffButton"_s), u"readable terms offer Power off"_s);
        w.expect(w.shown(u"eulaAcceptCheck"_s), u"the terms screen has no accept box"_s);
        w.expect(!w.enabled(u"nextButton"_s), u"Next is live before the terms are accepted"_s);
        w.tick(u"eulaAcceptCheck"_s);
        w.expect(w.enabled(u"nextButton"_s), u"Next is held after the terms were accepted"_s);
        return w.ok();
    });
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"prerelease"_s, u"eula"_s, u"disk"_s});
}

// eula-unreadable: the file exists and cannot be read. There is no way on
// and the screen offers Power off.
bool walkTermsUnreadable()
{
    QTemporaryDir dir;
    QFile bad(dir.filePath(u"eula.xml"_s));
    if (!bad.open(QIODevice::WriteOnly) || bad.write("<component><agreement type=\"eula\"><") < 0) {
        out << "FAIL: no bad terms file\n";
        return false;
    }
    bad.close();
    Walk w(u"terms-unreadable"_s, u"happy"_s, "none", u"60ms"_s, QString(), bad.fileName());
    w.toDisk(false, false, [&w]() {
        w.at(u"eula"_s);
        if (!w.ok())
            return false;
        const QString error = w.controller()->eulaError();
        w.expect(!error.isEmpty() && w.showsText(error), u"an unreadable terms file shows no error"_s);
        w.expect(!w.shown(u"eulaAcceptCheck"_s), u"unreadable terms can be accepted"_s);
        w.expect(w.shown(u"eulaPowerOffButton"_s), u"the unreadable terms screen has no Power off"_s);
        w.expect(!w.enabled(u"nextButton"_s), u"Next is live on unreadable terms"_s);
        return false;
    });
    return w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s, u"timezone"_s,
                     u"eula"_s});
}

// low-ram: the wizard starts on the requirements screen and holds Next
// until the person says to continue anyway.
bool walkLowRam()
{
    Walk w(u"low-ram"_s, u"low-ram"_s, "none");
    w.at(u"requirements"_s);
    w.expect(!w.enabled(u"nextButton"_s), u"Next is live under an unmet requirement"_s);
    w.expect(w.shown(u"powerOffButton"_s), u"the requirements screen has no Power off"_s);
    w.expect(w.shown(u"continueAnywayCheck"_s), u"the requirements screen has no Continue anyway"_s);
    if (w.ok())
        w.controller()->setContinueAnyway(true);
    settle(200);
    w.next(u"try-or-install"_s);
    return w.finish({u"requirements"_s, u"try-or-install"_s});
}

// no-uefi: no way on.
bool walkNoUefi()
{
    Walk w(u"no-uefi"_s, u"no-uefi"_s, "none");
    w.at(u"requirements"_s);
    w.expect(!w.enabled(u"nextButton"_s), u"Next is live without UEFI"_s);
    w.expect(!w.shown(u"continueAnywayCheck"_s), u"a boot without UEFI offers Continue anyway"_s);
    if (w.ok())
        w.controller()->setContinueAnyway(true);
    settle(200);
    w.expect(!w.enabled(u"nextButton"_s), u"Continue anyway opened a boot without UEFI"_s);
    return w.finish({u"requirements"_s});
}

// Whether the resolved mock fishermand knows a scenario by this name.
bool mockHasScenario(const QString &name)
{
    QProcess p;
    p.start(mockBinary(), {u"--list-scenarios"_s});
    if (!p.waitForFinished(5000)) {
        p.kill();
        p.waitForFinished(1000);
        return false;
    }
    const QString text = QString::fromUtf8(p.readAllStandardOutput() + p.readAllStandardError());
    // Whole names only (first token of a line): "x-online-required" must not match "online-required".
    for (const QString &line : text.split(u'\n'))
        if (line.trimmed().section(QRegularExpression(u"\\s"_s), 0, 0) == name)
            return true;
    return false;
}

// online-required: a mock scenario with is_live=false that needs a
// download, so the network step shows (and the Try button does not) between
// the time zone and the disk list. The shared/flow/screens.yaml
// `online-required` entry is the contract. The connectivity check is turned
// off (it would touch the real network), which reports an online host.
bool walkNetwork()
{
    qputenv("TUNA_INSTALLER_SKIP_CONN_CHECK", "1");
    bool ok = false;
    {
        Walk w(u"network"_s, u"online-required"_s, "none");
        w.toDisk(false, true);
        ok = w.finish({u"try-or-install"_s, u"language"_s, u"keyboard"_s, u"timezone"_s, u"keyboard"_s,
                       u"timezone"_s, u"network"_s, u"disk"_s});
    }
    qunsetenv("TUNA_INSTALLER_SKIP_CONN_CHECK");
    return ok;
}

} // namespace

int main(int argc, char *argv[])
{
    qputenv("QT_QPA_PLATFORM", "offscreen");
    qputenv("QT_QUICK_BACKEND", "software");
    qputenv("QSG_RENDER_LOOP", "basic");

    QApplication app(argc, argv);
    if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE"))
        QQuickStyle::setStyle(u"org.kde.desktop"_s);
    if (QIcon::themeName().isEmpty() || QIcon::themeName() == u"hicolor"_s)
        QIcon::setThemeName(u"breeze"_s);

    if (mockBinary().isEmpty()) {
        if (qEnvironmentVariableIsSet("TUNA_REQUIRE_FISHERMAND")) {
            out << "FAIL: TUNA_REQUIRE_FISHERMAND is set and there is no mock fishermand.\n";
            return 1;
        }
        out << "SKIP: no mock fishermand. Set FISHERMAND_BIN (go build ./fisherman/cmd/fishermand).\n";
        return 77;
    }
    QTemporaryDir home;
    qputenv("XDG_DATA_HOME", home.filePath(u"data"_s).toLocal8Bit());
    // The install log goes here.
    qputenv("XDG_STATE_HOME", home.filePath(u"state"_s).toLocal8Bit());
    qputenv("XDG_CACHE_HOME", home.filePath(u"cache"_s).toLocal8Bit());
    qputenv("BOOTC_INSTALLER_PRODUCT_NAME", "Marlin");
    // toDisk() names the layout.
    const LiveSession session("System Locale: LANG=en_GB.UTF-8\n    VC Keymap: gb\n   X11 Layout: gb\n",
                              "Europe/Berlin");
    if (!session.ok()) {
        out << "FAIL: no localectl for the walks\n";
        return 1;
    }

    int ran = 0;
    int failed = 0;
    int skipped = 0;
    const auto count = [&ran, &failed](bool ok) {
        ++ran;
        failed += ok ? 0 : 1;
    };
    count(walkLowRam());
    count(walkNoUefi());
    count(walkRst());
    if (mockHasScenario(u"online-required"_s)) {
        count(walkNetwork());
    } else if (qEnvironmentVariableIsSet("TUNA_REQUIRE_FISHERMAND")) {
        out << "FAIL: network walk: the mock fishermand has no online-required scenario "
               "(check the fisherman pin in screenshots-kde.yml)\n";
        count(false);
    } else {
        out << "SKIP: network walk: the mock fishermand has no online-required scenario "
               "(build a newer fishermand from tuna-os/fisherman)\n";
        ++skipped;
    }
    count(walkTerms());
    count(walkTermsUnreadable());
    count(walkHappy());
    count(walkMigrate());
    count(walkSoftReboot());
    count(walkExistingDataNoTpm());
    count(walkNoTpm());
    count(walkInhibitor());
    count(walkFailure(u"device-lost"_s, u"device_lost"_s));
    count(walkFailure(u"repart-error"_s, u"repart_failed"_s));
    count(walkCancel());
    out << (failed ? "FAILED: " : "PASSED: ") << (ran - failed) << " of " << ran << " walks";
    if (skipped)
        out << " (" << skipped << " skipped)";
    out << "\n";
    return failed ? 1 : 0;
}
