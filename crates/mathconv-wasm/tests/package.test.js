// The contents and the manifest of the packed package.

import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";

const directory = new URL("./node_modules/@mathconv/mathconv/", import.meta.url);

test("the package holds only the intended files", () => {
  assert.deepEqual(readdirSync(directory).sort(), [
    "LICENSE",
    "NOTICE",
    "README.md",
    "index.d.ts",
    "index.js",
    "mathconv_glue.js",
    "mathconv_glue_bg.wasm",
    "node.js",
    "package.json",
  ]);
});

test("the manifest describes the package", () => {
  const manifest = JSON.parse(readFileSync(new URL("package.json", directory)));
  assert.equal(manifest.name, "@mathconv/mathconv");
  assert.equal(manifest.license, "MIT");
  assert.equal(manifest.publishConfig.access, "public");
  assert.equal(manifest.type, "module");
  assert.equal(manifest.homepage, "https://mathconv.dev/");
  assert.equal(manifest.exports["."].types, "./index.d.ts");
  assert.ok(Object.keys(manifest.exports["."]).at(0) === "types");
  const readme = readFileSync(new URL("README.md", directory), "utf8");
  assert.match(readme, /^# @mathconv\/mathconv\n/);
  assert.match(readFileSync(new URL("LICENSE", directory), "utf8"), /MIT License/);
  assert.doesNotMatch(readFileSync(new URL("index.js", directory), "utf8"), /\{\{version\}\}/);
});
