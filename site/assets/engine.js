// The WebAssembly build of mathconv, shared by every converter on a page.
// The module is downloaded on the first call of `ready`.

import { Converter, init } from "./pkg/index.js";

let loading = null;

/** Resolves when the module is ready. */
export function ready() {
  loading ??= init();
  return loading;
}

const converters = new Map();

/** A converter from MathML to `target` with the engine `options`, cached. */
export function converter(target, options) {
  const key = target + JSON.stringify(options);
  if (!converters.has(key)) {
    converters.set(key, new Converter({ target, ...options }));
  }
  return converters.get(key);
}

/**
 * The engine options for a target from the chosen options: only those the
 * pair of formats takes.
 */
export function engineOptions(chosen, target) {
  const result = { drop_labels: chosen.drop_labels === true };
  if (target === "latex") {
    result.prefer_carried_tex = chosen.prefer_carried_tex === true;
    result.delimiters = chosen.delimiters ?? "none";
  }
  return result;
}

/**
 * The LaTeX body that the renderers draw for `text`, without delimiters,
 * and its display flag.
 */
export function renderable(text, chosen) {
  const result = converter("latex", { ...engineOptions(chosen, "latex"), delimiters: "none" }).result(text);
  return { tex: result.output, display: result.display };
}
