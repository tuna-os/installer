// The step runner.
//
// Modelled on KDE KISS's src/qml/Wizard.qml (https://github.com/KDE/kiss):
// each step is a self-contained SetupModule under modules/<name>/contents/ui,
// and the wizard slides between them with hand-rolled NumberAnimations rather
// than a SwipeView — KISS's comment is that a SwipeView is less performant and
// glitchy on window resize, and this inherits both the technique and the reason.
//
// SPDX-License-Identifier: GPL-3.0-only

pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import org.kde.kirigami as Kirigami

import org.tunaos.installer
import org.tunaos.installer.components as TunaComponents

Kirigami.Page {
    id: root

    leftPadding: 0
    rightPadding: 0
    topPadding: 0
    bottomPadding: 0

    // Starts on the first step that has something to show (requirements
    // only while a gate is unmet), so the first frame, and the readiness
    // stamp taken from it, name a real screen. Assignments replace the
    // binding as soon as the wizard moves.
    property int currentIndex: firstStep()
    readonly property int stepCount: stepsRepeater.count

    // The step that the header and the footer show: the one whose page takes
    // most of the step area. currentIndex changes before the first frame of
    // a slide, when the page of leavingIndex still fills the area. A header
    // on currentIndex named the next page over that one, for as long as the
    // slide took to move (#513).
    property int leavingIndex: 0
    readonly property int headerIndex: Math.abs(currentStepItemX) * 2 > width ? leavingIndex : currentIndex
    readonly property string headerStepId: stepIdAt(headerIndex)

    // The steps of this install, the one on screen included: a step that has
    // nothing to ask is not counted ("Step 5 of 18" came after "Step 3").
    // Read again at each step: a choice can add or remove a later one.
    property var shownSteps: [0]
    function updateShownSteps(): void {
        const shown = [];
        for (let i = 0; i < stepsModel.count; i++) {
            // After the install come the key and the handoff, which the
            // controller answers only when it has ended.
            const later = i > headerIndex && headerIndex <= stepIndex("install")
                && (stepsModel.get(i).stepId === "recovery-key" && InstallerController.encryptionType !== "none"
                    || stepsModel.get(i).stepId === "handoff") && InstallerController.daemonBackend;
            if (i === headerIndex || later || !stepSkipped(i)) {
                shown.push(i);
            }
        }
        shownSteps = shown;
    }
    readonly property int shownPosition: Math.max(0, shownSteps.indexOf(headerIndex))
    onHeaderIndexChanged: {
        updateShownSteps();
        headingFadeIn.restart();
    }
    readonly property string currentStepId: stepIdAt(currentIndex)
    function stepIdAt(index: int): string {
        return index >= 0 && index < stepsModel.count ? stepsModel.get(index).stepId : "";
    }

    // Install is held for the length of a double click each time the footer
    // comes to the confirm step, by a slide or by a jump over a skipped step
    // (a jump has no animation to wait for). It stays true on every other
    // step, so the button is held from the moment it turns into Install.
    property bool installHeld: true
    onHeaderStepIdChanged: {
        installHeld = true;
        if (headerStepId === "confirm") {
            installHoldTimer.restart();
        } else {
            installHoldTimer.stop();
        }
    }

    Timer {
        id: installHoldTimer
        interval: Math.min(700, Math.max(500, Application.styleHints.mouseDoubleClickInterval))
        onTriggered: root.installHeld = false
    }

    // Filled in by the delegates.
    property Control currentStepItem: null
    property Control nextStepItem: null
    property Control previousStepItem: null
    // The module of headerIndex: its nextEnabled holds the footer's button.
    property TunaComponents.SetupModule headerModule: null

    readonly property bool onFinalPage: currentIndex === stepCount - 1

    // The heading over each step. The confirm step's is the branding
    // contract's confirm_title, so a product can word the last page before
    // the disk is written; the others are structural step names.
    function stepTitle(index) {
        const step = stepsModel.get(index)
        return step.stepId === "confirm" ? InstallerController.text("confirm_title") : step.name
    }

    ListModel {
        id: stepsModel

        // The eighteen screens of shared/flow/screens.yaml, in its order.
        ListElement { stepId: "requirements";   name: qsTr("Requirements");          url: "modules/requirements/main.qml" }
        ListElement { stepId: "try-or-install"; name: qsTr("Try or Install");        url: "modules/tryorinstall/main.qml" }
        ListElement { stepId: "language";       name: qsTr("Language");              url: "modules/language/main.qml" }
        ListElement { stepId: "keyboard";       name: qsTr("Keyboard Layout");       url: "modules/keyboard/main.qml" }
        ListElement { stepId: "timezone";       name: qsTr("Time Zone");             url: "modules/timezone/main.qml" }
        ListElement { stepId: "network";        name: qsTr("Network");               url: "modules/network/main.qml" }
        ListElement { stepId: "prerelease";     name: qsTr("Disclaimer");            url: "modules/prerelease/main.qml" }
        ListElement { stepId: "eula";           name: qsTr("Terms of Use");          url: "modules/eula/main.qml" }
        ListElement { stepId: "rst";            name: qsTr("Intel RST");             url: "modules/rst/main.qml" }
        ListElement { stepId: "disk";           name: qsTr("Target Disk");           url: "modules/disk/main.qml" }
        ListElement { stepId: "wipe-or-free";   name: qsTr("Existing Data");         url: "modules/wipefree/main.qml" }
        ListElement { stepId: "encryption";     name: qsTr("Disk Encryption");       url: "modules/encryption/main.qml" }
        ListElement { stepId: "account";        name: qsTr("User Account");          url: "modules/account/main.qml" }
        ListElement { stepId: "confirm";        name: qsTr("Confirm Installation");  url: "modules/confirm/main.qml" }
        ListElement { stepId: "install";        name: qsTr("Installing");            url: "modules/progress/main.qml" }
        ListElement { stepId: "recovery-key";   name: qsTr("Recovery Key");          url: "modules/recoverykey/main.qml" }
        ListElement { stepId: "handoff";        name: qsTr("Handoff");               url: "modules/handoff/main.qml" }
        ListElement { stepId: "done";           name: qsTr("Finished");              url: "modules/done/main.qml" }
    }

    // The index of a step id, or -1.
    function stepIndex(stepId: string): int {
        for (let i = 0; i < stepsModel.count; i++) {
            if (stepsModel.get(i).stepId === stepId) {
                return i;
            }
        }
        return -1;
    }

    // The first step the wizard lands on: the model's first that has
    // something to show (requirements only while a gate is unmet).
    function firstStep(): int {
        let index = 0;
        while (index < stepsModel.count - 1 && stepSkipped(index)) {
            index++;
        }
        return index;
    }

    // After a failure or a cancel: forget the result and go back to the
    // disk step. Nothing here starts an install.
    function retry(): void {
        InstallerController.resetForRetry();
        goToStep(stepIndex("disk"));
    }

    Component.onCompleted: {
        updateShownSteps();
        Qt.callLater(root.focusStep);
    }

    // Step animation. Manually animating is more performant and less glitchy
    // with window resize than a SwipeView.
    property real previousStepItemX: 0
    property real currentStepItemX: 0
    property real nextStepItemX: 0

    NumberAnimation on previousStepItemX {
        id: previousStepAnim
        duration: Kirigami.Units.longDuration * 2
        easing.type: Easing.OutExpo
        onFinished: if (root.previousStepItemX !== 0 && root.previousStepItem) {
            root.previousStepItem.visible = false;
        }
    }

    NumberAnimation on currentStepItemX {
        id: currentStepAnim
        duration: Kirigami.Units.longDuration * 2
        easing.type: Easing.OutExpo
        onFinished: root.focusStep()
    }

    NumberAnimation on nextStepItemX {
        id: nextStepAnim
        duration: Kirigami.Units.longDuration * 2
        easing.type: Easing.OutExpo
        onFinished: if (root.nextStepItemX !== 0 && root.nextStepItem) {
            root.nextStepItem.visible = false;
        }
    }

    readonly property bool animating: previousStepAnim.running || currentStepAnim.running || nextStepAnim.running

    function activate(index: int): void {
        const item = stepsRepeater.itemAt(index);
        if (item && item.module && typeof item.module.onPageActivated === "function") {
            item.module.onPageActivated();
        }
    }

    // A step that has nothing to ask is never *landed on* by Next/Back, but
    // it stays in the model — and reachable by goToStep — so the step shape
    // and the harness walk survive. The rules live in the controller
    // (InstallerController.stepSkipped), where the backend tests pin them.
    function stepSkipped(index: int): bool {
        return InstallerController.stepSkipped(stepsModel.get(index).stepId);
    }

    function requestNextPage(): void {
        if (animating) {
            return;
        }
        let target = currentIndex + 1;
        while (target < stepCount && stepSkipped(target)) {
            target++;
        }
        if (target >= stepCount) {
            return;
        }
        if (target !== currentIndex + 1) {
            // A jump, not a slide: the slide animation below assumes
            // adjacent steps. Skips are rare (the account step only).
            goToStep(target);
            return;
        }

        previousStepItemX = 0;
        activate(currentIndex + 1);

        // In this order, so that the header does not name the new step before
        // its page has come in.
        leavingIndex = currentIndex;
        currentStepItemX = root.width;
        currentIndex++;
        currentStepItem.visible = true;

        previousStepAnim.to = -root.width;
        previousStepAnim.restart();
        currentStepAnim.to = 0;
        currentStepAnim.restart();
    }

    function requestPreviousPage(): void {
        if (animating) {
            return;
        }
        let target = currentIndex - 1;
        while (target >= 0 && stepSkipped(target)) {
            target--;
        }
        if (target < 0) {
            return;
        }
        if (target !== currentIndex - 1) {
            goToStep(target);
            return;
        }

        nextStepItemX = 0;
        activate(currentIndex - 1);

        // In this order, so that the header does not name the new step before
        // its page has come in.
        leavingIndex = currentIndex;
        currentStepItemX = -root.width;
        currentIndex--;
        currentStepItem.visible = true;

        nextStepAnim.to = root.width;
        nextStepAnim.restart();
        currentStepAnim.to = 0;
        currentStepAnim.restart();
    }

    /*!
     * Jump straight to a step, with no animation and no side effects beyond the
     * target module's onPageActivated().
     *
     * This exists for the screenshot harness. It is safe to walk every step
     * with it because nothing here — and nothing in any module's
     * onPageActivated() — can start an install: the only caller of
     * InstallerController.startInstall() is the Install button's onClicked
     * below. Worth stating, because the sibling XFCE installer *does* kick off
     * an install from its page-enter hook.
     */
    function goToStep(index: int): void {
        if (index < 0 || index >= stepCount) {
            return;
        }
        previousStepAnim.stop();
        currentStepAnim.stop();
        nextStepAnim.stop();

        activate(index);
        currentIndex = index;

        previousStepItemX = 0;
        nextStepItemX = 0;
        currentStepItemX = 0;

        for (let i = 0; i < stepsRepeater.count; ++i) {
            const item = stepsRepeater.itemAt(i);
            if (item) {
                item.visible = (i === index);
            }
        }
        headingFadeIn.complete();
        Qt.callLater(root.focusStep);
    }

    // Puts the keyboard focus on the first control of the step on screen: the
    // search field of a picker, the first field of a form. Without it the
    // focus stays on a control of the step that slid out (or nowhere) and the
    // keyboard cannot reach the new step. The footer buttons are never taken:
    // on the confirm step a stray Enter must not start the install, so a step
    // with no control of its own takes the focus on the step itself. The
    // reason is "other", not "tab", so no focus ring is drawn until a key
    // asks for one.
    function focusStep(): void {
        const step = currentStepItem;
        if (!step || !step.visible) {
            return;
        }
        let first = step.nextItemInFocusChain(true);
        let inside = false;
        for (let i = first; i; i = i.parent) {
            if (i === step) {
                inside = true;
                break;
            }
        }
        (inside ? first : step).forceActiveFocus(Qt.OtherFocusReason);
    }

    // Alt+Left and Alt+Right walk the wizard from the keyboard. They are the
    // same actions as the buttons, with the same guards; Next never fires on
    // the confirm or done step, where the button installs or quits.
    Shortcut {
        sequences: [StandardKey.Back]
        enabled: backButton.visible && backButton.enabled
        onActivated: root.requestPreviousPage()
    }

    Shortcut {
        sequences: [StandardKey.Forward]
        enabled: nextButton.visible && nextButton.enabled && !nextButton.isInstall && !nextButton.isClose
        onActivated: root.requestNextPage()
    }

    // The install runs on the install step and the wizard leaves that step
    // by itself when the backend ends the install.
    //
    // This is a state, not a reaction to the installCompleted signal alone.
    // An install can end before the slide to the install step is over, or
    // before it starts (a refused configuration fails inside
    // startInstall()). The signal then arrived while the wizard could not
    // move, and the wizard stayed on the install step for ever. So: the
    // install that this wizard started is over, the install step is on
    // screen, and no slide runs.
    //
    // installStarted is set only by the Install button. The screenshot
    // harness loads a finished state and jumps to the install step, and
    // must stay there.
    property bool installStarted: false
    readonly property bool installOver: installStarted && currentStepId === "install"
        && InstallerController.installFinished && !animating
    onInstallOverChanged: if (installOver) {
        installStarted = false;
        Qt.callLater(root.requestNextPage);
    }

    // Try-or-install, requirements, network, recovery-key, handoff and done
    // are hero pages that carry their own
    // heading; a header title over them only repeated it. The step
    // indicator still names them.
    readonly property bool heroStep: headerStepId === "try-or-install" || headerStepId === "requirements"
        || headerStepId === "network" || headerStepId === "recovery-key" || headerStepId === "handoff"
        || headerStepId === "done"

    // The wizard's actions sit in the page footer, each in a DialogButtonBox,
    // so the style owns the spacing and the buttons carry a role (Back rejects,
    // Next accepts). One box per button: a hidden button of a shared box still
    // takes room in its layout, and Back and Next hide on their own steps.
    // Enter is not bound to anything here: the confirm step must never start
    // an install from a stray Enter (DESIGN.md), and a focused button
    // activates on Enter and Space by itself.
    footer: Item {
        implicitHeight: footerRow.implicitHeight + Kirigami.Units.gridUnit * 2

        RowLayout {
            id: footerRow

            anchors.fill: parent
            anchors.margins: Kirigami.Units.gridUnit
            spacing: Kirigami.Units.smallSpacing

            DialogButtonBox {
                padding: 0
                background: null

                // No going back once fisherman has been handed the disk, and
                // none on the first step either (Back is already hidden
                // there by headerIndex > firstStep()).
                visible: root.headerIndex > root.firstStep()
                    && root.headerStepId !== "install"
                    && root.headerStepId !== "recovery-key"
                    && root.headerStepId !== "handoff"
                    && root.headerStepId !== "done"

                Button {
                    id: backButton
                    objectName: "backButton"
                    text: qsTr("Back")
                    icon.name: "arrow-left-symbolic"

                    DialogButtonBox.buttonRole: DialogButtonBox.RejectRole

                    onClicked: root.requestPreviousPage()
                }
            }

            Item {
                Layout.fillWidth: true
            }

            DialogButtonBox {
                padding: 0
                background: null

                // Hidden while fisherman runs (the install step advances
                // itself) and on steps whose content navigates: try-or-install
                // carries its own Try and Install now buttons, wipe-or-free
                // its own choice buttons.
                visible: root.headerStepId !== "install"
                    && root.headerStepId !== "try-or-install"
                    && root.headerStepId !== "wipe-or-free"
                    && root.headerStepId !== "recovery-key"
                    && root.headerStepId !== "handoff"

                Button {
                    id: nextButton
                    objectName: "nextButton"

                    readonly property bool isInstall: root.headerStepId === "confirm"
                    readonly property bool isClose: root.headerStepId === "done"

                    DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole

                    // Nicer to have the arrow on the side it's pointing to.
                    LayoutMirroring.enabled: !isInstall && !isClose
                        && Qt.application.layoutDirection === Qt.LeftToRight

                    // Branding copy on the two buttons that carry a product's voice:
                    // leaving the welcome page and starting the install.
                    text: isInstall ? InstallerController.text("confirm_button")
                        : (isClose ? qsTr("Close") : qsTr("Next"))
                    icon.name: isInstall ? "install-symbolic"
                        : (isClose ? "window-close-symbolic" : "arrow-right-symbolic")

                    // The button changes to "Install" with the step, while the
                    // page before still slides out or at once after a jump: a
                    // second press of a double click must not start the install.
                    // Held from the press that leads to confirm, while the
                    // footer is still the one of the page that slides out.
                    readonly property bool held: (isInstall || root.currentStepId === "confirm")
                        && (root.animating || root.installHeld)
                    enabled: (root.headerModule ? root.headerModule.nextEnabled : false)
                        && !held
                    // Install erases the disk: the one button in the colour of a
                    // thing that cannot be undone.
                    readonly property bool destructive: isInstall
                        && !(InstallerController.daemonBackend && InstallerController.selectedDiskHasData
                             && !InstallerController.selectedDiskForceErase
                             && InstallerController.installMode === "free_space")
                    highlighted: !destructive
                    Kirigami.Theme.inherit: !destructive
                    Kirigami.Theme.textColor: destructive ? Kirigami.Theme.negativeTextColor : undefined
                    icon.color: destructive ? Kirigami.Theme.negativeTextColor : "transparent"

                    // The one and only place an install is started.
                    onClicked: {
                        if (isClose) {
                            Qt.quit();
                        } else if (isInstall) {
                            if (held) {
                                return;
                            }
                            root.installStarted = true;
                            InstallerController.startInstall();
                            root.requestNextPage();
                        } else {
                            root.requestNextPage();
                        }
                    }
                }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // The page header, in the Header colour set: it continues the
        // title bar KWin draws for the window (Breeze paints both from the
        // same scheme colours), the way Kirigami pages of KDE apps look.
        // The step is a small label above the title; there is no dot strip,
        // which is no KDE convention (owner feedback 2026-11-29; Plasma
        // Setup shows only a centred title). The counter text stays
        // "Step N of M · Name": the e2e harness reads it (atspi_match
        // STEP_RE) and so does tests/walk.cpp.
        Rectangle {
            objectName: "stepHeader"

            Kirigami.Theme.inherit: false
            Kirigami.Theme.colorSet: Kirigami.Theme.Header
            color: Kirigami.Theme.backgroundColor

            implicitHeight: headerColumn.implicitHeight + Kirigami.Units.largeSpacing * 2
            Layout.fillWidth: true

            ColumnLayout {
                id: headerColumn

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: Kirigami.Units.gridUnit
                anchors.rightMargin: Kirigami.Units.gridUnit
                spacing: Kirigami.Units.smallSpacing

                Label {
                    objectName: "stepCounter"
                    text: qsTr("Step %1 of %2 · %3").arg(root.shownPosition + 1).arg(root.shownSteps.length)
                        .arg(stepsModel.get(root.headerIndex).name)
                    color: Kirigami.Theme.disabledTextColor
                    font: Kirigami.Theme.smallFont
                    horizontalAlignment: Text.AlignHCenter
                    elide: Text.ElideRight

                    Layout.fillWidth: true
                }

                Kirigami.Heading {
                    id: stepHeading
                    objectName: "stepHeading"

                    opacity: 0
                    visible: !root.heroStep
                    text: root.stepTitle(root.headerIndex)
                    level: 1
                    horizontalAlignment: Text.AlignHCenter
                    elide: Text.ElideRight

                    Layout.fillWidth: true

                    // The words change with the page, at once; only the fade
                    // in takes time. A fade out first would keep the old
                    // words over the new page.
                    NumberAnimation on opacity {
                        id: headingFadeIn
                        running: true
                        duration: Kirigami.Units.shortDuration
                        from: 0
                        to: 1
                    }
                }
            }
        }

        Kirigami.Separator {
            Layout.fillWidth: true
        }

        Item {
            id: stepsContainer

            // Looked up by the screenshot harness, which audits the pixels of
            // the step area specifically: the heading and the button row draw
            // on every step, so a whole-window audit would still find ink on a
            // step whose module rendered nothing at all.
            objectName: "stepsContainer"

            clip: true

            Layout.fillWidth: true
            Layout.fillHeight: true

            Repeater {
                id: stepsRepeater
                model: stepsModel
                delegate: PageDelegate {}
            }
        }
    }

    /*!
     * Delegate that represents each step in the wizard.
     */
    component PageDelegate: Control {
        id: item

        required property int index
        required property string url

        property TunaComponents.SetupModule module: null

        // Set once below, then by the wizard as it moves: not a binding,
        // so a step that slides out stays drawn until its slide ends.
        visible: false

        width: stepsContainer.width
        height: stepsContainer.height

        topPadding: Kirigami.Units.gridUnit
        bottomPadding: Kirigami.Units.gridUnit
        leftPadding: Kirigami.Units.gridUnit
        rightPadding: Kirigami.Units.gridUnit

        contentItem: module ? module.contentItem : null

        // The screen's accessible name (shared/flow/screens.yaml). A module
        // is a QObject, not an item: the name it declares reaches the
        // accessibility tree through this delegate, which is one.
        Accessible.role: Accessible.Pane
        Accessible.name: module ? module.Accessible.name : ""

        Component.onCompleted: {
            const component = Qt.createComponent(Qt.resolvedUrl(url));
            if (component.status === Component.Error) {
                console.error("failed to load step", url, component.errorString());
                return;
            }
            module = component.createObject(item) as TunaComponents.SetupModule;
            module.advanceRequested.connect(() => root.requestNextPage());
            module.retryRequested.connect(() => root.retry());
            visible = (index === root.currentIndex);
            updateRootItems();
        }

        Binding {
            target: item.module
            property: "cardWidth"
            value: Math.min(Kirigami.Units.gridUnit * 30,
                            item.width - Kirigami.Units.gridUnit * 4)
            when: item.module !== null
        }

        transform: Translate {
            x: {
                if (item.index === root.currentIndex - 1) {
                    return root.previousStepItemX;
                } else if (item.index === root.currentIndex + 1) {
                    return root.nextStepItemX;
                } else if (item.index === root.currentIndex) {
                    return root.currentStepItemX;
                }
                return 0;
            }
        }

        function updateRootItems(): void {
            if (index === root.currentIndex) {
                root.currentStepItem = item;
            } else if (index === root.currentIndex - 1) {
                root.previousStepItem = item;
            } else if (index === root.currentIndex + 1) {
                root.nextStepItem = item;
            }
            updateHeaderModule();
        }

        function updateHeaderModule(): void {
            if (index === root.headerIndex) {
                root.headerModule = module;
            }
        }

        Connections {
            target: root

            function onCurrentIndexChanged(): void {
                item.updateRootItems();
            }

            function onHeaderIndexChanged(): void {
                item.updateHeaderModule();
            }
        }
    }
}
