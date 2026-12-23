// The window and the hero pages on a small screen.
//
//   tuna-installer-layout <width> <height> <font size in pt>
//
// The real QML on an offscreen screen of that size; CMakeLists.txt has the
// cases. The window and its minimum size must fit the screen. On
// each hero page the content must start inside the page and the last button
// must be in view, at once or after scrolling. A centred column in a plain
// Item fails both: its top and its bottom are cut off.
//
// It uses the recipe backend with demo states: no daemon and no process, so
// it never skips. It starts no install.
//
// SPDX-License-Identifier: GPL-3.0-only

#include <QApplication>
#include <QEventLoop>
#include <QFile>
#include <QFont>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQuickItem>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QScreen>
#include <QTemporaryDir>
#include <QTextStream>
#include <QTimer>

#include <cstdlib>

#include "installercontroller.h"

using namespace Qt::StringLiterals;

namespace
{

QTextStream out(stdout);
int failures = 0;

void settle(int ms)
{
    QEventLoop loop;
    QTimer::singleShot(ms, &loop, &QEventLoop::quit);
    loop.exec();
}

void expect(bool condition, const QString &what)
{
    if (!condition) {
        out << "  FAIL: " << what << "\n";
        ++failures;
    }
}

QQuickItem *findItemByName(QQuickItem *root, const QString &name)
{
    if (!root || root->objectName() == name)
        return root;
    const QList<QQuickItem *> children = root->childItems();
    for (QQuickItem *child : children) {
        if (QQuickItem *found = findItemByName(child, name))
            return found;
    }
    return nullptr;
}

QRectF rectIn(const QQuickItem *item, const QQuickItem *page)
{
    return item->mapRectToItem(page, QRectF(0, 0, item->width(), item->height()));
}

QString describe(const QRectF &r)
{
    return u"y %1 to %2"_s.arg(qRound(r.top())).arg(qRound(r.bottom()));
}

// The Flickable around an item, or null on a page that cannot scroll.
QQuickItem *flickableOf(QQuickItem *item)
{
    for (QQuickItem *i = item; i; i = i->parentItem()) {
        if (i->inherits("QQuickFlickable"))
            return i;
    }
    return nullptr;
}

// `first` is the topmost item of the page and `last` its last button
// (the disclaimer has none: its last text).
void checkPage(QQuickWindow *window, int step, const QString &stepId, const QString &what,
               const QString &first, const QString &last)
{
    out << what << "\n";
    QMetaObject::invokeMethod(window, "goToStep", Q_ARG(int, step));
    settle(300);
    expect(window->property("currentStepId").toString() == stepId, u"step %1 is not %2"_s.arg(step).arg(stepId));

    QQuickItem *page = findItemByName(window->contentItem(), u"stepsContainer"_s);
    QQuickItem *top = findItemByName(page, first);
    QQuickItem *button = findItemByName(page, last);
    if (!page || !top || !button || !top->isVisible() || !button->isVisible()) {
        expect(false, u"%1 or %2 is not on the page"_s.arg(first, last));
        return;
    }
    QQuickItem *flick = flickableOf(button);
    // A page keeps its scroll position from an earlier visit.
    if (flick)
        flick->setProperty("contentY", 0);

    const qreal height = page->height();
    const QRectF topRect = rectIn(top, page);
    expect(topRect.top() >= 0, u"%1 starts above the page: %2"_s.arg(first, describe(topRect)));

    // As far down as a person can scroll, and no further.
    if (flick) {
        const qreal end = flick->property("contentHeight").toReal() - flick->height();
        flick->setProperty("contentY", qMax(0.0, end));
        settle(100);
    }
    const QRectF buttonRect = rectIn(button, page);
    expect(buttonRect.top() >= 0 && buttonRect.bottom() <= height,
           u"%1 cannot be reached: %2 on a page of %3"_s.arg(last, describe(buttonRect)).arg(qRound(height)));
}

} // namespace

int main(int argc, char *argv[])
{
    const QSize wanted = argc == 4 ? QSize(atoi(argv[1]), atoi(argv[2])) : QSize();
    const double fontSize = argc == 4 ? atof(argv[3]) : 0;
    if (wanted.isEmpty() || fontSize <= 0) {
        out << "usage: tuna-installer-layout <width> <height> <font size in pt>\n";
        return 2;
    }

    QTemporaryDir dir;
    // The offscreen platform has one screen of 800x800 unless a file says
    // otherwise.
    const QString screenFile = dir.filePath(u"screen.json"_s);
    {
        QFile file(screenFile);
        if (!file.open(QIODevice::WriteOnly))
            return 1;
        file.write(u"{\"screens\":[{\"name\":\"small\",\"x\":0,\"y\":0,\"width\":%1,\"height\":%2,"
                   "\"logicalDpi\":96,\"logicalBaseDpi\":96,\"dpr\":1}]}"_s
                       .arg(wanted.width()).arg(wanted.height()).toUtf8());
    }
    qputenv("QT_QPA_PLATFORM", "offscreen:configfile=" + screenFile.toLocal8Bit());
    qputenv("QT_QUICK_BACKEND", "software");
    qputenv("QSG_RENDER_LOOP", "basic");
    qputenv("XDG_DATA_HOME", dir.filePath(u"data"_s).toLocal8Bit());
    qputenv("XDG_STATE_HOME", dir.filePath(u"state"_s).toLocal8Bit());
    qputenv("XDG_CACHE_HOME", dir.filePath(u"cache"_s).toLocal8Bit());
    qputenv("TUNA_INSTALLER_BACKEND", "legacy");
    qputenv("BOOTC_INSTALLER_FAKE_PROBE", LAYOUT_PROBE_FIXTURE);
    qputenv("BOOTC_INSTALLER_PRODUCT_NAME", "Marlin");

    QApplication app(argc, argv);
    if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE"))
        QQuickStyle::setStyle(u"org.kde.desktop"_s);
    if (QIcon::themeName().isEmpty() || QIcon::themeName() == u"hicolor"_s)
        QIcon::setThemeName(u"breeze"_s);
    QFont font(u"Noto Sans"_s);
    font.setPointSizeF(fontSize);
    QApplication::setFont(font);

    const QSize screen = QGuiApplication::primaryScreen()->availableSize();
    if (screen != wanted) {
        out << "FAIL: the offscreen screen is " << screen.width() << "x" << screen.height() << "\n";
        return 1;
    }

    QQmlApplicationEngine engine;
    engine.loadFromModule("org.tunaos.installer"_L1, "Main"_L1);
    auto *window = engine.rootObjects().isEmpty()
        ? nullptr : qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst());
    auto *controller = engine.singletonInstance<InstallerController *>(u"org.tunaos.installer"_s,
                                                                      u"InstallerController"_s);
    if (!window || !controller) {
        out << "FAIL: the QML did not load\n";
        return 1;
    }
    window->show();
    settle(500);

    // The window as it opens: nothing here resizes it before this check.
    out << "window " << window->width() << "x" << window->height() << ", minimum "
        << window->minimumWidth() << "x" << window->minimumHeight() << "\n";
    expect(window->minimumWidth() <= screen.width() && window->minimumHeight() <= screen.height(),
           u"the minimum size is larger than the screen"_s);
    expect(window->width() <= screen.width() && window->height() <= screen.height(),
           u"the window is larger than the screen"_s);

    // The pages are judged at the size of the screen, also when the window
    // did not fit it.
    window->setMinimumSize(QSize(0, 0));
    window->resize(screen);
    settle(200);

    // The path of the log and its Copy button show only with a log file. It
    // goes to XDG_STATE_HOME, the temporary directory.
    controller->openLogFile();

    const QString log = u"{\"type\":\"complete\",\"message\":\"Installation complete!\"}\n"_s;
    const QString key = u"{\"type\":\"recovery_key\",\"key\":"
                        "\"mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf\"}\n"_s;

    // The step numbers are the places in shared/flow/screens.yaml.
    checkPage(window, 0, u"requirements"_s, u"requirements"_s, u"requirementsIcon"_s, u"powerOffButton"_s);
    checkPage(window, 1, u"try-or-install"_s, u"welcome"_s, u"tryLogo"_s, u"installNowButton"_s);
    checkPage(window, 5, u"network"_s, u"network"_s, u"networkIcon"_s, u"networkRecheckButton"_s);
    checkPage(window, 6, u"prerelease"_s, u"disclaimer"_s, u"prereleaseIcon"_s, u"prereleaseBody"_s);
    controller->loadDemoState(key + log, 0);
    checkPage(window, 15, u"recovery-key"_s, u"recovery key"_s, u"recoveryIcon"_s, u"recoveryDoneButton"_s);
    checkPage(window, 16, u"handoff"_s, u"handoff"_s, u"handoffIcon"_s, u"handoffContinueButton"_s);
    checkPage(window, 17, u"done"_s, u"done"_s, u"doneLogo"_s, u"copyLogButton"_s);
    controller->loadDemoState(log, 1);
    checkPage(window, 17, u"done"_s, u"failed"_s, u"doneLogo"_s, u"copyLogButton"_s);

    out << (failures ? "FAILED" : "PASSED") << "\n";
    return failures ? 1 : 0;
}
