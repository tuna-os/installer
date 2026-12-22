// Runs the region half of ui/recipe.js without a QML engine.
//
// stdin: {"picks": <regionPicks()>, "session": {locale, keyboard, timezone}}.
// stdout: {"target": <the ConfigureTarget keys>, "recipe": <the recipe keys>}.
// installer/region_test.go runs this and sends the target to the mock daemon.
//
//     node tests/region-target.mjs < input.json
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const here = dirname(fileURLToPath(import.meta.url));
const src = readFileSync(join(here, "..", "ui", "recipe.js"), "utf8")
  .split("\n")
  .filter((l) => !l.startsWith(".pragma"))
  .join("\n");
const lib = {};
vm.runInNewContext(src, lib);

const input = JSON.parse(readFileSync(0, "utf8"));
const region = lib.effectiveRegion(input.picks, input.session);
process.stdout.write(JSON.stringify({ target: lib.targetKeys(region), recipe: lib.regionKeys(region) }) + "\n");
