// The entry of the package under the `node` export condition: it loads
// the WebAssembly module synchronously on import, so `init` is not needed.

import { readFileSync } from "node:fs";
import { initSync } from "./index.js";

initSync(readFileSync(new URL("./mathconv_glue_bg.wasm", import.meta.url)));

export * from "./index.js";
