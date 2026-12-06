// Converts the formulas that the pages of the website show, and renders
// LaTeX with KaTeX, for `cargo xtask site`. It loads the npm package that
// the site runs, through its public API, and the KaTeX of the render
// check.
//
// Usage: node convert.mjs <package directory> <node_modules directory>
// Standard input holds a JSON array of requests, each either
// `{input, source, target, options}`, a conversion, or `{tex, display}`, a
// rendering; standard output receives a JSON array of the answers in the
// same order: `{output, display, takenFrom, fallbacks}` or `{html}`.

import { readFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [pkg, modules] = process.argv.slice(2).map((path) => resolve(path));
const { Converter, init } = await import(pathToFileURL(join(pkg, "index.js")).href);
await init(await readFile(join(pkg, "mathconv_glue_bg.wasm")));
const { default: katex } = await import(pathToFileURL(join(modules, "katex/dist/katex.mjs")).href);

// KaTeX in strict mode, as the render check and the site run it.
function strict(code, message) {
  const unknownInText =
    code === "unknownSymbol" ||
    (code === "symbolNotInFont" && message.endsWith("and mode 'text'"));
  return unknownInText ? "ignore" : "error";
}

let text = "";
for await (const chunk of process.stdin) {
  text += chunk;
}

const answers = JSON.parse(text).map((request) => {
  if ("tex" in request) {
    return {
      html: katex.renderToString(request.tex, {
        displayMode: request.display,
        throwOnError: true,
        strict,
        trust: false,
      }),
    };
  }
  return new Converter({ source: request.source, target: request.target, ...request.options }).result(
    request.input,
  );
});
process.stdout.write(JSON.stringify(answers));
