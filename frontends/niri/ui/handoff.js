.pragma library

// The body of the handoff page (page 14): what the page says for each mode
// of Probe's handoff hint. Kept out of installer.qml so that
// tests/handoff-copy.mjs can read it without a QML engine.
//
// The modes are the wire spellings of fisherman's Handoff enum: migrate,
// soft_reboot, reboot. Anything else (missing, empty, the prose spelling
// soft-reboot) reads as the reboot copy, as the probe parser does.
function handoffBody(mode, started, error) {
    if (error !== "" && error !== undefined && error !== null)
        return error
    if (!started)
        return qsTr("Handing the installed system over…")
    if (mode === "migrate")
        return qsTr("The live session has become the installed system. Data from this session carries over.")
    if (mode === "soft_reboot")
        return qsTr("Restart now to boot into the installed copy. Data from this session does not carry over.")
    return qsTr("Restart now to boot into the installed system.")
}
