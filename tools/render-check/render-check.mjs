// Runs KaTeX and MathJax on LaTeX strings.
//
// Standard input holds one JSON object per line and standard output
// answers each line with one JSON object, in the same order. Requests:
//
//   {"tex": "x^2", "display": false}
//       {"katex": null, "mathjax": null}: each renderer's error message,
//       or null when it accepts the string.
//   {"compare": ["x^2", "x^{2}"], "display": false}
//       {"same": true}: whether KaTeX renders both strings to the same
//       MathML once reduced to element names and text. When KaTeX
//       rejects a string, "same" is false and "errors" holds the
//       message of each string, null for one that renders.
//   {"command": "\\leq"}
//       {"katex": true, "mathjax": true}: whether each renderer accepts
//       the control sequence alone as a formula in math mode.
//   {"operator": "sin"}
//       {"katex": true, "mathjax": true}: whether each renderer defines
//       the control sequence as an operator that renders its name.
//   {"versions": true}
//       {"katex": "0.19.1", "mathjax": "4.1.3"}
//   {"flush": true}
//       no answer line; writes the answers still held back. Answers are
//       held in blocks of 1000 and written at the end of the input, so
//       a client that keeps the process open sends this after each
//       batch of requests.

import { createInterface } from "node:readline";
import { createRequire } from "node:module";

import katex from "katex";
import { init } from "@mathjax/src";
import { handleRetriesFor } from "@mathjax/src/js/util/Retries.js";
import { STATE } from "@mathjax/src/js/core/MathItem.js";
import { SerializedMmlVisitor } from "@mathjax/src/js/core/MmlTree/SerializedMmlVisitor.js";

const require = createRequire(import.meta.url);
const version = (name) => require(`${name}/package.json`).version;

// Strict mode `error` rejects everything KaTeX would only approximate,
// except an unknown Unicode character in text, which KaTeX's default
// settings accept and which the engine writes inside `\text` with the
// fallback `unmapped-character`. KaTeX reports such a character as
// `unknownSymbol` when no script table knows it, and as
// `symbolNotInFont` in text mode when its fonts lack it; a symbol that
// math mode lacks metrics for stays an error. `unicodeTextInMathMode`
// is raised only for characters in math mode, so it stays an error too.
function strict(errorCode, errorMessage) {
  const unknownInText =
    errorCode === "unknownSymbol" ||
    (errorCode === "symbolNotInFont" && errorMessage.endsWith("and mode 'text'"));
  return unknownInText ? "ignore" : "error";
}

function katexOptions(display, output) {
  return {
    displayMode: display,
    throwOnError: true,
    strict,
    trust: false,
    output,
  };
}

// MathJax reads TeX with its default packages plus `textmacros`, minus
// `noundefined`, which would turn an undefined control sequence into red
// text instead of an error. Errors are thrown, not drawn.
const MathJax = await init({
  loader: { versionWarnings: false, load: ["input/tex", "adaptors/liteDOM", "[tex]/textmacros"] },
  tex: {
    packages: { "[+]": ["textmacros"], "[-]": ["noundefined"] },
    formatError(_jax, error) {
      throw error;
    },
  },
});
const document = MathJax.startup.document;
const texInput = document.inputJax[0];
const serializer = new SerializedMmlVisitor();

// Converts with MathJax; the first use of an autoloaded extension needs
// an asynchronous load, which handleRetriesFor waits for.
async function mathjaxTree(tex, display) {
  texInput.reset();
  return handleRetriesFor(() =>
    document.convert(tex, { display, end: STATE.CONVERT }),
  );
}

// The first line of an error, without the underlining that KaTeX adds to
// the part of the input it quotes.
function message(error) {
  return String(error?.message ?? error)
    .split("\n")[0]
    .replaceAll("\u0332", "");
}

async function mathjaxError(tex, display) {
  try {
    await mathjaxTree(tex, display);
    return null;
  } catch (error) {
    return message(error);
  }
}

function katexError(tex, display) {
  try {
    katex.renderToString(tex, katexOptions(display, "htmlAndMathml"));
    return null;
  } catch (error) {
    return message(error);
  }
}

// KaTeX's MathML without attributes and without the annotation that
// repeats the TeX source.
function reduced(tex, display) {
  return katex
    .renderToString(tex, katexOptions(display, "mathml"))
    .replace(/<annotation[\s\S]*?<\/annotation>/g, "")
    .replace(/<(\/?)([A-Za-z][A-Za-z0-9]*)[^>]*>/g, "<$1$2>");
}

function compare(pair, display) {
  const rendered = pair.map((tex) => {
    try {
      return { mathml: reduced(tex, display) };
    } catch (error) {
      return { error: message(error) };
    }
  });
  if (rendered.some((result) => "error" in result)) {
    return { same: false, errors: rendered.map((result) => result.error ?? null) };
  }
  return { same: rendered[0].mathml === rendered[1].mathml };
}

// Whether each renderer accepts the control sequence alone as a formula,
// which a command that needs an argument does not.
async function accepts(command) {
  return {
    katex: katexError(command, false) === null,
    mathjax: (await mathjaxError(command, false)) === null,
  };
}

// The text of MathML without tags, character references or white space.
function textOf(mathml) {
  return mathml
    .replace(/<[^>]*>/g, "")
    .replace(/&#x([0-9A-Fa-f]+);/g, (_, hex) =>
      String.fromCodePoint(parseInt(hex, 16)),
    )
    .replace(/\s/g, "");
}

// Whether the control sequence renders as the operator name, with or
// without the function application sign, before its argument. Names of
// several words, such as "lim inf", match without their spaces.
async function operator(name) {
  const tex = `\\${name} x`;
  const operatorText = (mathml) => textOf(mathml) === `${name}x` || textOf(mathml) === `${name}\u2061x`;
  let katexAccepts = false;
  try {
    katexAccepts = operatorText(reduced(tex, false));
  } catch {}
  let mathjaxAccepts = false;
  try {
    const tree = await mathjaxTree(tex, false);
    mathjaxAccepts = operatorText(serializer.visitTree(tree));
  } catch {}
  return { katex: katexAccepts, mathjax: mathjaxAccepts };
}

async function answer(request) {
  const display = request.display === true;
  if ("tex" in request) {
    return {
      katex: katexError(request.tex, display),
      mathjax: await mathjaxError(request.tex, display),
    };
  }
  if ("compare" in request) return compare(request.compare, display);
  if ("command" in request) return accepts(request.command);
  if ("operator" in request) return operator(request.operator);
  if ("versions" in request) {
    return { katex: version("katex"), mathjax: version("@mathjax/src") };
  }
  throw new Error("unknown request");
}

const lines = createInterface({ input: process.stdin, crlfDelay: Infinity });
let pending = [];
async function flush() {
  if (pending.length === 0) return;
  const text = pending.join("");
  pending = [];
  if (!process.stdout.write(text)) {
    await new Promise((resolve) => process.stdout.once("drain", resolve));
  }
}
for await (const line of lines) {
  if (line.trim() === "") continue;
  let response;
  try {
    const request = JSON.parse(line);
    if (request.flush === true) {
      await flush();
      continue;
    }
    response = await answer(request);
  } catch (error) {
    response = { failure: message(error) };
  }
  pending.push(JSON.stringify(response) + "\n");
  if (pending.length >= 1000) await flush();
}
await flush();
