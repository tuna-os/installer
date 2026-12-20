.pragma library

// The body of the handoff page (page 14): what the page says for each mode
// of Probe's handoff hint. Kept out of installer.qml so that
// tests/handoff-copy.mjs can read it without a QML engine.
//
// The modes are the wire spellings of fisherman's Handoff enum: migrate,
// soft_reboot, reboot. Anything else (missing, empty, the prose spelling
// soft-reboot) reads as the reboot copy, as the probe parser does.
// tr is the QML qsTr, passed in so the strings stay in the installer
// translation context and the binding re-evaluates on retranslate.
function handoffBody(mode, started, error, tr) {
    if (error !== "" && error !== undefined && error !== null)
        return error
    if (!started)
        return tr("Handing the installed system over…")
    if (mode === "migrate")
        return tr("The live session has become the installed system. Data from this session carries over.")
    if (mode === "soft_reboot")
        return tr("Restart now to boot into the installed copy. Data from this session does not carry over.")
    return tr("Restart now to boot into the installed system.")
}
