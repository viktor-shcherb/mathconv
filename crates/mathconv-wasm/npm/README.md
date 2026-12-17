# @mathconv/mathconv

mathconv converts math formulas between MathML, the markup that web
pages, e-books and journal articles use for mathematics, LaTeX and plain
text. It writes LaTeX in one consistent style, and the text it writes
reads back as the same formula. This package is the WebAssembly build of its Rust core, with
TypeScript declarations, for Node.js 22.12 and later, Deno 2.9 and
later, bundlers and browsers.
It converts a formula the same way as the Python package and the
[playground](https://mathconv.dev/).

## Installation

```sh
npm install @mathconv/mathconv
```

mathconv is in early development: until 1.0, output and API can change
between releases, so pin a version if you need reproducible output.

## Usage

```js
import { convert, Converter } from "@mathconv/mathconv";

const mathml = "<math><msqrt><msup><mi>x</mi><mn>2</mn></msup><mo>+</mo><mn>1</mn></msqrt></math>";
convert(mathml); // "\\sqrt{x^2 + 1}"
convert(mathml, { target: "text" }); // "sqrt(x^2 + 1)"

const converter = new Converter({ delimiters: "dollar" });
converter.convertBatch(["<math><mi>a</mi></math>", '<math display="block"><mi>b</mi></math>']);
// ["$a$", "$$b$$"]
const result = converter.result("<math><mi>E</mi><mo>=</mo><mi>m</mi><msup><mi>c</mi><mn>2</mn></msup></math>");
result.output; // "$E = mc^2$"
result.fallbacks; // []: anything left unconverted would be listed here

convert("\\sqrt{x^2+1}", { source: "latex" }); // "\\sqrt{x^2 + 1}"
convert("$a \\le \\frac12$", { source: "latex", target: "text" }); // "a ≤ 1/2"
convert("sqrt(x^2 + 1) <= 1/2", { source: "text" }); // "\\sqrt{x^2 + 1} \\leq \\frac{1}{2}"
```

In Node.js and Deno the WebAssembly module loads when the package is
imported, and in Node.js `require("@mathconv/mathconv")` works as well.
Deno needs permission to read the package's `.wasm` file, granted with
`--allow-read`. Other runtimes that follow the `node` export condition
are expected to work but are not tested. In browsers and bundlers, load
the module once before converting:

```js
import { init, convert } from "@mathconv/mathconv";

await init();
```

`init()` fetches the module from next to the package's JavaScript, which
works with webpack, Vite and ES modules loaded directly in the browser.
With other setups, such as esbuild, pass the address or the bytes of the
module, which the package exports as `@mathconv/mathconv/mathconv.wasm`.

## Documentation

The [JavaScript API reference](https://mathconv.dev/docs/guide/javascript-api/)
describes the API, its errors and loading the module in each
environment, and [Conversion options](https://mathconv.dev/docs/guide/options/)
the options. The [documentation](https://mathconv.dev/docs/) covers
what mathconv does and how well, and what the output looks like.

## Licence

mathconv is released under the MIT licence. `NOTICE` covers the W3C
data its symbol tables are generated from.
