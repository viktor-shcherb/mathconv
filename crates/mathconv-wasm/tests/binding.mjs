// Converts formulas through the built WebAssembly module, as the website
// loads it. `cargo xtask site` runs it with the directory that holds
// `mathconv.js` and `mathconv_bg.wasm`.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const directory = resolve(process.argv[2]);
const binding = await import(pathToFileURL(join(directory, "mathconv.js")).href);
await binding.default({ module_or_path: await readFile(join(directory, "mathconv_bg.wasm")) });
const { Converter, convert } = binding;

const root = "<math><msqrt><msup><mi>x</mi><mn>2</mn></msup><mo>+</mo><mn>1</mn></msqrt></math>";
assert.equal(convert(root), "\\sqrt{x^2 + 1}");
assert.equal(convert(root, "mathml", "text"), "sqrt(x^2 + 1)");

const dollar = new Converter("mathml", "latex", { delimiters: "dollar" });
const display = dollar.result('<math display="block"><mi>b</mi></math>');
assert.equal(display.output, "$$b$$");
assert.equal(display.display, true);
assert.equal(display.taken_from, "markup");
assert.deepEqual(display.fallbacks, []);
assert.deepEqual(dollar.convert_batch(["<math><mi>a</mi></math>", "<math/>"]), ["$a$", ""]);

const [unknown] = new Converter().result("<math><foo>ab</foo></math>").fallbacks;
assert.equal(unknown.code, "unknown-element");
assert.equal(unknown.detail, "foo");

const annotated =
  '<math><semantics><mi>x</mi><annotation encoding="application/x-tex">\\chi</annotation></semantics></math>';
const carried = new Converter(undefined, undefined, { prefer_carried_tex: true }).result(annotated);
assert.equal(carried.output, "\\chi");
assert.equal(carried.taken_from, "annotation");

assert.throws(() => new Converter("mathml", "html"), { message: /html/ });
assert.throws(() => new Converter("mathml", "text", { delimiters: "dollar" }), Error);
assert.throws(() => new Converter("mathml", "latex", { drop_labels: 1 }), TypeError);
assert.throws(() => convert(root, "mathml", "latex", { colour: true }), { message: /colour/ });
