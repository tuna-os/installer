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

    // Tab may move the focus to a control that is scrolled out of view.
    function reveal(item) {
        for (let p = item; p; p = p.parent) {
            if (p !== flick.contentItem)
                continue
            const top = item.mapToItem(flick.contentItem, 0, 0).y
            const margin = Theme.focusRingOffset
            if (top - margin < flick.contentY)
                flick.contentY = Math.max(0, top - margin)
            else if (top + item.height + margin > flick.contentY + flick.height)
                flick.contentY = Math.min(flick.contentHeight - flick.height,
                                          top + item.height + margin - flick.height)
            return
        }
    }
    Connections {
        target: flick.Window.window
        function onActiveFocusItemChanged() {
            if (flick.interactive)
                flick.reveal(flick.Window.window.activeFocusItem)
        }
    }
}
