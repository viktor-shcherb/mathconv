// The entry of the package under the `node` export condition, which
// Node.js and Deno use: it reads the WebAssembly module from disk, which
// Deno allows with `--allow-read`, and instantiates it synchronously on
// import, so `init` is not needed.

import { readFileSync } from "node:fs";
import { initSync } from "./index.js";

initSync(readFileSync(new URL("./mathconv_glue_bg.wasm", import.meta.url)));

export * from "./index.js";
