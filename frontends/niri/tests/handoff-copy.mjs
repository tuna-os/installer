// Runs ui/handoff.js, the copy of the handoff page, without a QML engine.
//
// stdin: {"mode": ..., "started": bool, "error": str}. stdout: the body
// text, as JSON. installer/handoff_test.go runs this for each mode.
//
//     node tests/handoff-copy.mjs < input.json
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const here = dirname(fileURLToPath(import.meta.url));
const src = readFileSync(join(here, "..", "ui", "handoff.js"), "utf8")
  .split("\n")
  .filter((l) => !l.startsWith(".pragma"))
  .join("\n");
// qsTr is a QML global; with no catalog it returns its argument.
const lib = { qsTr: (s) => s };
vm.runInNewContext(src, lib);

const input = JSON.parse(readFileSync(0, "utf8"));
process.stdout.write(
  JSON.stringify(lib.handoffBody(input.mode, input.started, input.error || "")),
);
