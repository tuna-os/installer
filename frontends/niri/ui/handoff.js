.pragma library

// Which body the handoff page (page 14) shows, as a key. installer.qml maps
// each key to a qsTr literal, so lupdate extracts the strings; this file holds
// no user-facing text and tests/handoff-copy.mjs can read it without a QML
// engine.
//
// The modes are the wire spellings of fisherman's Handoff enum: migrate,
// soft_reboot, reboot. Anything else (missing, empty, the prose spelling
// soft-reboot) reads as the reboot copy, as the probe parser does.
function handoffKey(mode, started, error) {
    if (error !== "" && error !== undefined && error !== null)
        return "error"
    if (!started)
        return "pending"
    if (mode === "migrate")
        return "migrate"
    if (mode === "soft_reboot")
        return "soft_reboot"
    return "reboot"
}
