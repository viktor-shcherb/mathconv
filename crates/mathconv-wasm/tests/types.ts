// Checked by `tsc`: the declarations describe the API as the tests use it.

import { Converter, convert, init, initSync, version } from "@mathconv/mathconv";
import type { Fallback, FallbackCode, Options, Result } from "@mathconv/mathconv";

await init();
await init(new URL("https://example.org/mathconv.wasm"));
await init(fetch("mathconv.wasm"));
initSync(new Uint8Array(0));

const text: string = convert("<math/>", { target: "text", drop_labels: true });
const options: Options = { source: "mathml", target: "latex", delimiters: "paren", prefer_carried_tex: true };
const converter = new Converter(options);
const outputs: string[] = converter.convertBatch(new Set([text, version]));
const result: Result = converter.result(outputs[0] ?? "");
const display: boolean = result.display;
const origin: "markup" | "annotation" | "alttext" = result.takenFrom;
const fallbacks: Fallback[] = converter.resultBatch([text]).flatMap((each) => each.fallbacks);
const codes: FallbackCode[] = fallbacks.map((fallback) => fallback.code);
console.log(display, origin, codes, converter.convert(text));

// @ts-expect-error: the delimiters are named
new Converter({ delimiters: "brackets" });
// @ts-expect-error: options are given by name
convert("<math/>", "mathml");
// @ts-expect-error: the input is a string
convert(3);
