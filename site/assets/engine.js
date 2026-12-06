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

/**
 * A converter from `source` to `target` with the engine `options`,
 * cached.
 */
export function converter(source, target, options) {
  const key = `${source} ${target} ${JSON.stringify(options)}`;
  if (!converters.has(key)) {
    converters.set(key, new Converter({ source, target, ...options }));
  }
  return converters.get(key);
}

/**
 * The engine options for a pair of formats from the chosen options: only
 * those the pair takes.
 */
export function engineOptions(chosen, source, target) {
  const result = { drop_labels: chosen.drop_labels === true };
  if (target === "latex") {
    result.delimiters = chosen.delimiters ?? "none";
    if (source === "mathml") {
      result.prefer_carried_tex = chosen.prefer_carried_tex === true;
    }
  }
  return result;
}

/**
 * The LaTeX body that the renderers draw for `text` in the source format
 * `source`, without delimiters, and its display flag.
 */
export function renderable(text, source, chosen) {
  const options = { ...engineOptions(chosen, source, "latex"), delimiters: "none" };
  const result = converter(source, "latex", options).result(text);
  return { tex: result.output, display: result.display };
}
