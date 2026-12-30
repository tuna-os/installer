import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "."

// A page, or a dialog, that scrolls when its one child is taller than the
// space it has (a large TUNA_TEXT_SCALE, mostly). While the child fits,
// nothing is clipped, nothing scrolls, and the child sees the viewport as
// its parent.
Flickable {
    id: flick

    readonly property Item body: contentItem.children.length > 0 ? contentItem.children[0] : null

    // At scale 1 a page in a layout is as tall as its content, as without
    // this item: the default rendering does not change.
    Layout.minimumHeight: Theme.textScale > 1 || !body ? 0 : body.implicitHeight

    contentWidth: width
    contentHeight: Math.max(height, body ? body.implicitHeight : 0)
    clip: contentHeight > height
    interactive: contentHeight > height
    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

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
