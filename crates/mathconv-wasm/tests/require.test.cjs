// The package loaded with `require`, from CommonJS.

const assert = require("node:assert/strict");
const { test } = require("node:test");

const { Converter, convert } = require("@mathconv/mathconv");

test("require loads the same API", () => {
  assert.equal(convert("<math><msqrt><mi>x</mi></msqrt></math>"), "\\sqrt{x}");
  assert.deepEqual(new Converter({ target: "text" }).convertBatch(["<math><mi>a</mi></math>"]), ["a"]);
});
