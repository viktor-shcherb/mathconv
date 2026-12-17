// The public API of the package, as Node.js loads it.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Converter, convert, init, initSync, version } from "@mathconv/mathconv";

const ROOT = "<math><msqrt><msup><mi>x</mi><mn>2</mn></msup><mo>+</mo><mn>1</mn></msqrt></math>";

test("convert converts one formula with the options given", () => {
  assert.equal(convert(ROOT), "\\sqrt{x^2 + 1}");
  assert.equal(convert(ROOT, { target: "text" }), "sqrt(x^2 + 1)");
  assert.equal(convert(ROOT, { source: "mathml", target: "latex", delimiters: "paren" }), "\\(\\sqrt{x^2 + 1}\\)");
  assert.equal(convert("<math><mi>a</mi></math>", { delimiters: undefined }), "a");
});

test("the module is ready on import, and init does nothing more", async () => {
  await init();
  initSync(new Uint8Array(0));
  assert.equal(convert("<math><mi>x</mi></math>"), "x");
});

test("a converter keeps its options", () => {
  const dollar = new Converter({ delimiters: "dollar" });
  assert.equal(dollar.convert("<math><mi>a</mi></math>"), "$a$");
  assert.equal(dollar.convert('<math display="block"><mi>b</mi></math>'), "$$b$$");
  assert.equal(new Converter().convert("<math><mi>a</mi></math>"), "a");
  assert.equal(new Converter({ target: "text" }).convert(ROOT), "sqrt(x^2 + 1)");
});

test("a result has the output, the display flag, its origin and the fallbacks", () => {
  const result = new Converter({ delimiters: "dollar" }).result('<math display="block"><mi>b</mi></math>');
  assert.deepEqual(result, { output: "$$b$$", display: true, takenFrom: "markup", fallbacks: [] });
  const partial = new Converter().result("<math><foo>ab</foo></math>");
  assert.deepEqual(partial.fallbacks, [{ code: "unknown-element", detail: "foo" }]);
  assert.deepEqual(new Converter().result("no formula").fallbacks, [{ code: "no-math", detail: "" }]);
});

test("carried TeX is taken when preferred", () => {
  const annotated =
    '<math><semantics><mi>x</mi><annotation encoding="application/x-tex">\\chi</annotation></semantics></math>';
  const result = new Converter({ prefer_carried_tex: true }).result(annotated);
  assert.equal(result.output, "\\chi");
  assert.equal(result.takenFrom, "annotation");
  assert.equal(new Converter().result(annotated).output, "x");
});

test("the latex source reads LaTeX and the preamble defines macros", () => {
  assert.equal(convert("$a \\le \\frac12$", { source: "latex" }), "a \\leq \\frac{1}{2}");
  const converter = new Converter({ source: "latex", preamble: "\\newcommand{\\R}{\\mathbb{R}}" });
  assert.equal(converter.convert("$x \\in \\R$"), "x \\in \\mathbb{R}");
});

test("LaTeX delimiters give the display flag, and LaTeX fallbacks name what was kept", () => {
  const converter = new Converter({ source: "latex" });
  assert.deepEqual(converter.result("\\[x\\]"), { output: "x", display: true, takenFrom: "markup", fallbacks: [] });
  assert.equal(converter.result("$x$").display, false);
  assert.equal(converter.result("\\begin{equation}x\\end{equation}").display, true);
  assert.deepEqual(converter.result("$\\foo{x} + y^{2$").fallbacks, [
    { code: "unknown-command", detail: "\\foo" },
    { code: "unbalanced-group", detail: "{" },
  ]);
  assert.deepEqual(converter.convertBatch(["\\ce{H2O}", "\\newcommand{\\x}{y} \\x", "\\x"]), ["\\ce{H2O}", "y", "\\x"]);
  const preamble = new Converter({ source: "latex", target: "text", preamble: "\\DeclareMathOperator{\\tr}{tr}" });
  assert.equal(preamble.convert("$\\tr A$"), "tr A");
});

test("the text source reads typed math, and text output reads back as itself", () => {
  assert.equal(convert("sqrt(x^2 + 1) <= 1/2", { source: "text" }), "\\sqrt{x^2 + 1} \\leq \\frac{1}{2}");
  assert.equal(
    convert("a <= 1/2", { source: "text", target: "mathml" }),
    "<math><mi>a</mi><mo>≤</mo><mfrac><mn>1</mn><mn>2</mn></mfrac></math>",
  );
  const text = convert(ROOT, { target: "text" });
  assert.equal(convert(text, { source: "text", target: "text" }), text);
  assert.throws(() => new Converter({ source: "text", preamble: "\\newcommand{\\R}{\\mathbb{R}}" }), {
    message: /preamble/,
  });
});

test("drop_labels leaves out row labels", () => {
  const labelled =
    "<math><mtable><mlabeledtr><mtd><mtext>(1)</mtext></mtd><mtd><mi>a</mi></mtd></mlabeledtr></mtable></math>";
  const kept = new Converter().convert(labelled);
  const dropped = new Converter({ drop_labels: true }).convert(labelled);
  assert.match(kept, /\(1\)/);
  assert.doesNotMatch(dropped, /\(1\)/);
});

test("batches keep input order, and each formula is converted on its own", () => {
  const formulas = [
    "<math><mi>a</mi></math>",
    '<math display="block"><mi>b</mi></math>',
    "",
    "<math><mi>c</mi><mo>",
    "<math><mi>é</mi><mo>∑</mo><mi>𝐱</mi></math>",
  ];
  const converter = new Converter({ delimiters: "dollar" });
  const outputs = converter.convertBatch(formulas);
  assert.deepEqual(
    outputs,
    formulas.map((formula) => converter.convert(formula)),
  );
  assert.deepEqual(outputs.slice(0, 3), ["$a$", "$$b$$", ""]);
  const results = converter.resultBatch(formulas);
  assert.deepEqual(
    results,
    formulas.map((formula) => converter.result(formula)),
  );
  assert.deepEqual(converter.convertBatch([]), []);
  assert.deepEqual(converter.resultBatch([]), []);
});

test("batches take any iterable of strings", () => {
  const converter = new Converter();
  const formulas = new Set(["<math><mi>a</mi></math>", "<math><mi>b</mi></math>"]);
  assert.deepEqual(converter.convertBatch(formulas), ["a", "b"]);
  assert.deepEqual(
    converter.resultBatch(formulas.values()).map((result) => result.output),
    ["a", "b"],
  );
});

test("large batches and inputs outside ASCII cross the boundary intact", () => {
  const converter = new Converter({ target: "text" });
  const formulas = [];
  for (let index = 0; index < 5000; index += 1) {
    const letter = index % 3 === 0 ? "α" : index % 3 === 1 ? "𝔸" : "x";
    formulas.push(`<math><mi>${letter.repeat(1 + (index % 40))}</mi><mn>${index}</mn></math>`);
  }
  const outputs = converter.convertBatch(formulas);
  assert.equal(outputs.length, formulas.length);
  for (let index = 0; index < formulas.length; index += 1) {
    assert.equal(outputs[index], converter.convert(formulas[index]));
  }
  const long = `<math><mtext>${"ü".repeat(200000)}</mtext></math>`;
  assert.equal(converter.convert(long), "ü".repeat(200000));
  assert.equal(converter.convert("<math><mi>a</mi></math>"), "a");
});

test("unknown formats, options and values throw Error", () => {
  assert.throws(() => new Converter({ target: "html" }), (error) => {
    assert.equal(error.constructor, Error);
    assert.match(error.message, /unknown target format "html"/);
    return true;
  });
  assert.throws(() => new Converter({ colour: true }), { name: "Error", message: /unknown option `colour`/ });
  assert.throws(() => new Converter({ delimiters: "brackets" }), { message: /unknown value "brackets"/ });
  assert.throws(() => convert(ROOT, { target: "text", delimiters: "dollar" }), { message: /delimiters/ });
  assert.throws(() => new Converter({ target: "text", prefer_carried_tex: true }), { message: /prefer_carried_tex/ });
  assert.throws(() => new Converter({ source: "latex", prefer_carried_tex: true }), { message: /prefer_carried_tex/ });
});

test("values of the wrong type throw TypeError", () => {
  assert.throws(() => new Converter({ drop_labels: 1 }), {
    name: "TypeError",
    message: "the option `drop_labels` takes a boolean",
  });
  assert.throws(() => new Converter({ delimiters: true }), { name: "TypeError", message: /takes a string/ });
  assert.throws(() => new Converter({ target: 3 }), { name: "TypeError", message: /`target` takes a string/ });
  assert.throws(() => new Converter({ source: "latex", preamble: 1 }), { name: "TypeError", message: /`preamble` takes a string/ });
  assert.throws(() => convert(3), { name: "TypeError", message: "the input must be a string, not number" });
  assert.throws(() => new Converter().result(null), { name: "TypeError", message: /not null/ });
  const converter = new Converter();
  assert.throws(() => converter.convertBatch(["<math/>", 1]), {
    name: "TypeError",
    message: "item 1 of the batch must be a string, not number",
  });
  assert.throws(() => converter.resultBatch("<math/>"), { name: "TypeError", message: /iterable of strings/ });
  assert.throws(() => converter.convertBatch(5), { name: "TypeError" });
});

test("the version is the version of the package", async () => {
  const { readFile } = await import("node:fs/promises");
  const manifest = JSON.parse(await readFile(new URL(import.meta.resolve("@mathconv/mathconv/package.json"))));
  assert.equal(version, manifest.version);
  assert.match(version, /^\d+\.\d+\.\d+(-(alpha|beta|rc)\.\d+)?(-dev\.0|\.dev\.0)?$/);
});
