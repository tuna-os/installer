#!/usr/bin/env python3
"""The AT-SPI check of the GPU capture (#753), called by run.sh.

`python3 -I atspi-dump.py dump OUT.json PID` writes the tree (role and name of
each node) of the Quickshell process PID. It needs pyatspi and a running
AT-SPI bus. `python3 -I atspi-dump.py report DIR` compares DIR/atspi/*.json
with the "Accessible names" table of docs/harness.md, then writes and prints
DIR/atspi-report.md. It only reports, so it always exits 0.

A dump has the status "ok", "empty" (the whole tree was read and Quickshell has
no widget node) or "failed" (the tool could not tell). A node that could not be
read, or was cut at MAX_DEPTH, carries an "error"; the report lists these.
"""
import json
import pathlib
import re
import sys

HARNESS = pathlib.Path(__file__).resolve().parents[2] / "docs" / "harness.md"
# The table rows that give no literal name: their roles are listed instead.
ROLES = ("push button", "button", "list item", "heading", "dialog")
VARIABLE = "QT_LINUX_ACCESSIBILITY_ALWAYS_ON"
MAX_DEPTH = 40
MAX_ERRORS = 5  # distinct read errors listed per dump


def walk(node):
    yield node
    for child in node.get("children", []):
        yield from walk(child)


def dump_node(acc, depth=0):
    node = {"role": "", "name": "", "children": []}
    try:
        node["role"] = acc.getRoleName()
        node["name"] = acc.name or ""
        count = acc.childCount
        if count < 0:
            node["error"] = "the child count could not be read"
        elif count and depth >= MAX_DEPTH:
            node["error"] = f"cut at depth {MAX_DEPTH}"
        else:
            for i in range(count):
                child = acc.getChildAtIndex(i)
                if child is None:
                    node["error"] = "a child could not be read"
                else:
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


def errors(tree):
    """The distinct read errors of a dumped tree."""
    return list(dict.fromkeys(n["error"] for n in walk(tree) if "error" in n)) if tree else []


def running(pid):
    """False when the process is gone or a zombie."""
    try:
        stat = pathlib.Path(f"/proc/{pid}/stat").read_text(encoding="utf-8", errors="replace")
        return stat.rsplit(") ", 1)[1][0] not in "ZXx"
    except (OSError, IndexError):
        return False


def find_app(desktop, pid):
    """(application of pid or None, names on the bus, read errors).

    Only the PID counts: an earlier Quickshell can still be on the bus, and its
    tree must not pass for this one.
    """
    found, names, unread = None, [], []
    for i in range(desktop.childCount):
        try:
            app = desktop.getChildAtIndex(i)
            if app is None:
                raise LookupError("an application could not be read")
            owner = app.get_process_id()
            if owner == pid:
                found = app
            elif owner <= 0:
                raise LookupError("an application has no process ID")
            names.append(app.name or "")
        except Exception as err:
            unread.append(f"{type(err).__name__}: {err}")
    return found, names, unread


def take(pid):
    gone = f"quickshell (pid {pid}) is not running"
    try:
        enabled = check_bus()
        import pyatspi

        if not running(pid):
            return {"status": "failed", "error": gone}
        app, names, unread = find_app(pyatspi.Registry.getDesktop(0), pid)
        record = {"enabled": enabled, "apps": names, "tree": None}
        if app is not None:
            record["tree"] = dump_node(app)
            problems = errors(record["tree"])
        else:
            problems = unread
            if any("quickshell" in n.lower() for n in names):
                problems.append(f"the quickshell on the bus does not have pid {pid}")
        widgets = app is not None and any(w["children"] for w in record["tree"]["children"])
        if not running(pid):
            problems.append("quickshell exited during the dump")
            if app is not None:
                record["tree"]["error"] = problems[-1]
        record["status"] = "ok" if widgets else "failed" if problems else "empty"
        if record["status"] == "failed":
            record["error"] = "; ".join(problems[:MAX_ERRORS])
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
        if "failed" in states:
            text += " in the dumps that were read"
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
        found = errors(d.get("tree"))
        if found and d["status"] != "failed":
            more = f" (and {len(found) - MAX_ERRORS} more)" if len(found) > MAX_ERRORS else ""
            lines.append(f"- {name} incomplete: {'; '.join(found[:MAX_ERRORS])}{more}")

    nodes = [(page, n) for page, d in with_var.items() if d.get("tree")
             for n in walk(d["tree"])]
    readable = any(d["status"] != "failed" for d in with_var.values())
    incomplete = any(d["status"] == "failed" or errors(d.get("tree"))
                     for d in with_var.values())
    absent = ("unknown" if not readable else
              "not seen (some dumps are incomplete)" if incomplete else "missing")
    lines += ["", f"## Names of harness.md (dumps with {VARIABLE}=1)", "",
              "A name is also missing when no captured page shows its element.", ""]
    for name in expected_names():
        hits = [(page, n.get("role")) for page, n in nodes if n.get("name") == name]
        if hits:
            roles = ", ".join(sorted({role for _, role in hits}))
            pages = ", ".join(sorted({page for page, _ in hits}))
            lines.append(f"- `{name}`: present ({roles}; {pages})")
        else:
            lines.append(f"- `{name}`: {absent}")
    lines += ["", "## Buttons, list rows, headings and dialogs in the trees", ""]
    if incomplete:
        lines.append("Some dumps are incomplete, so these lists may be short.")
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
