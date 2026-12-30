import QtQuick
import QtQuick.Controls
import "."

// A page, or a dialog, that scrolls when its one child is taller than the
// space it has (a large TUNA_TEXT_SCALE, mostly). While the child fits,
// nothing is clipped, nothing scrolls, and the child sees the viewport as
// its parent.
Flickable {
    id: flick

    readonly property Item body: contentItem.children.length > 0 ? contentItem.children[0] : null

    // No minimum height from the body, at any scale: a page that was never
    // shown is not at its real width, its wrapped text is far too tall, and
    // a StackLayout gives the largest minimum to every page.

    contentWidth: width
    contentHeight: Math.max(height, body ? body.implicitHeight : 0)
    clip: contentHeight > height
    interactive: contentHeight > height
    // The bar stays while there is more below, so that it is not missed.
    ScrollBar.vertical: ScrollBar {
        policy: flick.interactive ? ScrollBar.AlwaysOn : ScrollBar.AsNeeded
    }

    // What has the keyboard focus stays in view when the sizes change.
    function refocus() {
        if (flick.Window.window) Qt.callLater(flick.Window.window.revealFocus)
    }
    onHeightChanged: refocus()
    onContentHeightChanged: refocus()
}
