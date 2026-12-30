#!/usr/bin/env python3
"""The AT-SPI check of the GPU capture (#753), called by run.sh.

`python3 -I atspi-dump.py dump OUT.json PID` writes the tree (role and name of
each node) of the Quickshell process PID. It needs pyatspi and a running
AT-SPI bus. `python3 -I atspi-dump.py report DIR` compares DIR/atspi/*.json
with the "Accessible names" table of docs/harness.md, then writes and prints
DIR/atspi-report.md. It only reports, so it always exits 0.

A dump has the status "ok", "empty" (the bus answers, but has no widget node of
Quickshell) or "failed" (the tool could not tell).
"""
import json
import pathlib
import re
import sys

HARNESS = pathlib.Path(__file__).resolve().parents[2] / "docs" / "harness.md"
# The table rows that give no literal name: their roles are listed instead.
ROLES = ("push button", "button", "list item", "heading", "dialog")
VARIABLE = "QT_LINUX_ACCESSIBILITY_ALWAYS_ON"


def walk(node):
    yield node
    for child in node.get("children", []):
        yield from walk(child)


def dump_node(acc, depth=0):
    node = {"role": "", "name": "", "children": []}
    try:
        node["role"] = acc.getRoleName()
        node["name"] = acc.name or ""
        if depth < 40:
            for i in range(acc.childCount):
                child = acc.getChildAtIndex(i)
                if child is not None:
                    node["children"].append(dump_node(child, depth + 1))
    except Exception as err:  # a node can vanish while we read it
        node["error"] = str(err)
    return node


def check_bus():
    """Raise when the AT-SPI bus or its registry does not answer.

    pyatspi only warns then and shows an empty desktop, which would read as
    Quickshell lacking AT-SPI. Returns org.a11y.Status.IsEnabled.
    """
    from gi.repository import Gio, GLib

    def call(bus, name, path, interface, method, args=None):
        return bus.call_sync(name, path, interface, method, args, None,
                             Gio.DBusCallFlags.NONE, 5000, None).unpack()[0]

    session = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    launcher = (session, "org.a11y.Bus", "/org/a11y/bus")
    address = call(*launcher, "org.a11y.Bus", "GetAddress")
    a11y = Gio.DBusConnection.new_for_address_sync(
        address,
        Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT
        | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,
        None, None)
    call(a11y, "org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root",
         "org.a11y.atspi.Accessible", "GetChildren")
    return call(*launcher, "org.freedesktop.DBus.Properties", "Get",
                GLib.Variant("(ss)", ("org.a11y.Status", "IsEnabled")))


def take(pid):
    try:
        enabled = check_bus()
        import pyatspi

        desktop = pyatspi.Registry.getDesktop(0)
        apps = [desktop.getChildAtIndex(i) for i in range(desktop.childCount)]
        apps = [a for a in apps if a is not None]
        found = [a for a in apps if a.get_process_id() == pid] or [
            a for a in apps if "quickshell" in (a.name or "").lower()]
        record = {"enabled": enabled, "apps": [a.name or "" for a in apps]}
        record["tree"] = dump_node(found[0]) if found else None
        windows = record["tree"]["children"] if found else []
        record["status"] = "ok" if any(w["children"] for w in windows) else "empty"
        return record
    except Exception as err:
        return {"status": "failed", "error": f"{type(err).__name__}: {err}"}


def expected_names(harness=HARNESS):
    text = harness.read_text(encoding="utf-8")
    table = text.split("## Accessible names", 1)[1].split("\n## ", 1)[0]
    rows = [line.split("|") for line in table.splitlines() if line.startswith("|")]
    return [n for row in rows for n in re.findall(r"`([^`]+)`", row[2])]


def load(path):
    try:
        record = json.loads(path.read_text(encoding="utf-8"))
        record["status"]
    except (ValueError, KeyError, TypeError):
        return {"status": "failed", "error": "the dump file is cut off"}
    return record


def verdict(dumps):
    states = [d["status"] for d in dumps.values()]
    if not states:
        return "no dump was taken"
    if "ok" in states:
        text = "tree not empty"
    elif "empty" in states:
        text = "tree empty"
    else:
        text = "dump tool failed"
    counts = ", ".join(f"{states.count(s)} {s}" for s in ("ok", "empty", "failed"))
    return f"{text} ({counts})"


def report(out):
    dumps = {p.stem: load(p) for p in sorted((out / "atspi").glob("*.json"))}
    with_var = {k: v for k, v in dumps.items() if not k.startswith("no-env-")}
    without = {k: v for k, v in dumps.items() if k.startswith("no-env-")}
    lines = [
        "# AT-SPI check (niri)",
        "",
        f"- With {VARIABLE}=1: {verdict(with_var)}",
        f"- Without the variable: {verdict(without)}",
    ]
    for name, d in dumps.items():
        if d["status"] == "failed":
            lines.append(f"- {name} failed: {d.get('error', 'unknown')}")
        elif name.startswith("no-env-") or d["status"] == "empty":
            lines.append(f"- {name}: IsEnabled={d.get('enabled')}, "
                         f"applications on the bus: {d.get('apps')}")

    nodes = [(page, n) for page, d in with_var.items() if d.get("tree")
             for n in walk(d["tree"])]
    readable = any(d["status"] != "failed" for d in with_var.values())
    lines += ["", f"## Names of harness.md (dumps with {VARIABLE}=1)", "",
              "A name is also missing when no captured page shows its element.", ""]
    for name in expected_names():
        hits = [(page, n.get("role")) for page, n in nodes if n.get("name") == name]
        if hits:
            roles = ", ".join(sorted({role for _, role in hits}))
            pages = ", ".join(sorted({page for page, _ in hits}))
            lines.append(f"- `{name}`: present ({roles}; {pages})")
        else:
            lines.append(f"- `{name}`: {'missing' if readable else 'unknown'}")
    lines += ["", "## Buttons, list rows, headings and dialogs in the trees", ""]
    for role in ROLES:
        names = sorted({n["name"] for _, n in nodes
                        if n.get("role") == role and n.get("name")})
        if names:
            lines.append(f"- {role}: " + ", ".join(f"`{n}`" for n in names))
    text = "\n".join(lines) + "\n"
    (out / "atspi-report.md").write_text(text, encoding="utf-8")
    return text


def main(argv):
    if argv[0] == "dump":
        record = take(int(argv[2]))
        pathlib.Path(argv[1]).write_text(json.dumps(record, indent=1), encoding="utf-8")
    else:
        print(report(pathlib.Path(argv[1])))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
