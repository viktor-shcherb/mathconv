// The entry of browsers and bundlers, which loads the WebAssembly module
// only when asked. Node.js imports it here by its path, since the package
// gives it the entry that loads the module on import.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

const directory = new URL("./node_modules/@mathconv/mathconv/", import.meta.url);
const mathconv = await import(new URL("index.js", directory));
const wasm = new URL(import.meta.resolve("@mathconv/mathconv/mathconv.wasm"));

test("converting before init throws", () => {
  assert.throws(() => mathconv.convert("<math><mi>x</mi></math>"), { message: /call `await init\(\)` first/ });
  assert.throws(() => new mathconv.Converter(), { message: /not initialised/ });
});

test("init loads the module from its bytes, once", async () => {
  const bytes = await readFile(wasm);
  await Promise.all([mathconv.init(bytes), mathconv.init(Promise.resolve(bytes))]);
  assert.equal(mathconv.convert("<math><mi>x</mi></math>"), "x");
  await mathconv.init();
  mathconv.initSync(new Uint8Array(0));
  assert.deepEqual(new mathconv.Converter({ target: "text" }).convertBatch(["<math><mn>1</mn></math>"]), ["1"]);
});
