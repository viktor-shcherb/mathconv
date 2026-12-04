// The JavaScript examples of the package's README and of the JavaScript
// page of the user guide. An example is a statement followed by its value
// in a comment, as in `// "x^2"`, on the same line or on the next; the
// value may be followed by `:` and an explanation. A comment that starts
// with the name of an error class, as in `// Error: the option ...`,
// states that the statement throws that error with that message. Blocks
// without such comments, such as signatures, are not run.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import * as mathconv from "@mathconv/mathconv";

const DOCUMENTS = {
  "README.md": new URL("./node_modules/@mathconv/mathconv/README.md", import.meta.url),
  "docs/guide/11-javascript-api.md": new URL("../../../docs/guide/11-javascript-api.md", import.meta.url),
};
const STATED = /^(.*?);?\s*\/\/ (.*)$/;
const THROWN = /^(Error|TypeError): (.*)$/;

/** The value of a comment: the longest prefix that is a JavaScript expression. */
function value(comment) {
  for (let end = comment.length; end > 0; end -= 1) {
    try {
      return new Function(`return (${comment.slice(0, end)});`)();
    } catch {
      // A shorter prefix may be the value.
    }
  }
  throw new Error(`no value in the comment ${comment}`);
}

/** The assertion that a statement gives what its comment states. */
function assertion(statement, comment) {
  const thrown = comment.match(THROWN);
  if (thrown !== null) {
    return `assert.throws(() => ${statement}, { name: ${JSON.stringify(thrown[1])}, message: ${JSON.stringify(thrown[2])} });`;
  }
  return `assert.deepEqual(${statement}, ${JSON.stringify(value(comment))});`;
}

/** The block as a function body that asserts each value it states. */
function checked(block) {
  const statements = [];
  for (const line of block.split("\n")) {
    const stated = line.match(STATED);
    if (line.startsWith("import ")) {
      continue;
    } else if (stated === null) {
      statements.push(line);
    } else if (stated[1].trim() === "") {
      statements.push(assertion(statements.pop().replace(/;$/, ""), stated[2]));
    } else {
      statements.push(assertion(stated[1], stated[2]));
    }
  }
  return statements.join("\n");
}

for (const [name, url] of Object.entries(DOCUMENTS)) {
  const text = readFileSync(url, "utf8");
  const blocks = [...text.matchAll(/^```js\n(.*?)^```/gms)]
    .map((match) => match[1])
    .filter((block) => block.split("\n").some((line) => STATED.test(line)));

  test(`${name} has examples`, () => {
    assert.ok(blocks.length > 0);
  });

  for (const [index, block] of blocks.entries()) {
    test(`example ${index + 1} of ${name} gives the values it states`, async () => {
      const AsyncFunction = (async () => {}).constructor;
      const names = Object.keys(mathconv);
      const run = new AsyncFunction("assert", ...names, checked(block));
      await run(assert, ...names.map((name) => mathconv[name]));
    });
  }
}
