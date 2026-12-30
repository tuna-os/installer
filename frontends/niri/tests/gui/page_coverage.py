"""Which pages ui/installer.qml has, and which of them have no capture.

No Qt here, so tests/unit/ can run it without the harness's runtime.
"""

import re


def qml_page_names(qml):
    """The wizard's `pageNames`: one per StackLayout child, in index order."""
    block = re.search(r"property var pageNames: \[(.*?)\]", qml, re.S)
    if not block:
        raise ValueError("installer.qml has no pageNames list")
    return re.findall(r'qsTr\("([^"]*)"\)', block.group(1))


def uncaptured(names, captured):
    """The pages whose index is in none of `captured`."""
    seen = set(captured)
    return [name for index, name in enumerate(names) if index not in seen]
