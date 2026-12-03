// The playground: converts the input with the WebAssembly build of
// mathconv on every change and shows the output, the rendered LaTeX, the
// browser's own drawing of the input and the details of the result.

import init, { Converter } from "./pkg/mathconv.js";
import { EXAMPLES } from "./examples.js";
import { safeMath } from "./sanitize.js";
import { decode, encode } from "./share.js";

const REPOSITORY = "https://github.com/viktor-shcherb/mathconv";
const DEFAULTS = {
  target: "latex",
  delimiters: "none",
  prefer_carried_tex: false,
  drop_labels: false,
  renderer: "katex",
};
/** Input that a report link carries in full; longer input is cut. */
const REPORT_INPUT = 6000;

const $ = (id) => document.getElementById(id);
const form = $("options");
const input = $("input");
const gutter = $("gutter");
const output = $("output");
const rendered = $("rendered");
const native = $("native");
const example = $("example");
const fallbackButton = $("fallbacks");
const fallbackList = $("fallback-list");
const { version, commit } = document.body.dataset;

// Options

function options() {
  const data = new FormData(form);
  return {
    target: data.get("target"),
    delimiters: data.get("delimiters") ?? DEFAULTS.delimiters,
    prefer_carried_tex: data.has("prefer_carried_tex"),
    drop_labels: data.has("drop_labels"),
  };
}

function renderer() {
  return document.querySelector('input[name="renderer"]:checked').value;
}

function setOptions(state) {
  const merged = { ...DEFAULTS, ...state };
  for (const name of ["target", "delimiters", "renderer"]) {
    const radio = document.querySelector(`input[name="${name}"][value="${merged[name]}"]`);
    if (radio) {
      radio.checked = true;
    }
  }
  for (const name of ["prefer_carried_tex", "drop_labels"]) {
    form.elements[name].checked = merged[name] === true;
  }
  syncControls();
}

/** Options of the `latex` target are disabled for the `text` target. */
function syncControls() {
  const latex = options().target === "latex";
  for (const element of form.querySelectorAll('[data-for="latex"]')) {
    for (const control of element.querySelectorAll("input")) {
      control.disabled = !latex;
    }
  }
  $("output-title").textContent = latex ? "Output · LaTeX" : "Output · text";
}

/** The engine options of a converter: only those its formats take. */
function engineOptions(chosen, target) {
  const result = { drop_labels: chosen.drop_labels };
  if (target === "latex") {
    result.prefer_carried_tex = chosen.prefer_carried_tex;
  }
  return result;
}

const converters = new Map();

function converter(target, engine) {
  const key = target + JSON.stringify(engine);
  if (!converters.has(key)) {
    converters.set(key, new Converter("mathml", target, engine));
  }
  return converters.get(key);
}

// Conversion

/** Mean time of one conversion, from repeated runs over about 4 ms. */
function timeOf(chosen, text) {
  let runs = 0;
  const start = performance.now();
  let elapsed = 0;
  do {
    chosen.convert(text);
    runs += 1;
    elapsed = performance.now() - start;
  } while (elapsed < 4 && runs < 100000);
  return elapsed / runs;
}

function formatTime(milliseconds) {
  const micro = milliseconds * 1000;
  if (micro < 10) {
    return `${micro.toFixed(1)} µs`;
  }
  if (micro < 1000) {
    return `${Math.round(micro)} µs`;
  }
  return `${(micro / 1000).toFixed(1)} ms`;
}

let latest = null;

function convert() {
  const chosen = options();
  const text = input.value;
  const engine = engineOptions(chosen, chosen.target);
  if (chosen.target === "latex") {
    engine.delimiters = chosen.delimiters;
  }
  const main = converter(chosen.target, engine);
  const result = main.result(text);
  latest = {
    text,
    chosen,
    output: result.output,
    display: result.display,
    takenFrom: result.taken_from,
    fallbacks: result.fallbacks.map((f) => ({ code: f.code, detail: f.detail })),
    time: timeOf(main, text),
  };
  output.textContent = result.output;
  showStatus(latest);
  updateReport(latest);
  // The renderers take the LaTeX body, without delimiters.
  const body = converter("latex", { ...engineOptions(chosen, "latex"), delimiters: "none" }).result(text);
  renderLatex(body.output, body.display);
  renderNative(text);
}

function showStatus(result) {
  const count = result.fallbacks.length;
  const state = $("state");
  state.textContent = count === 0 ? "● fully converted" : "● not fully converted";
  state.className = count === 0 ? "ok" : "partial";
  fallbackButton.textContent = `fallbacks: ${count}`;
  fallbackButton.disabled = count === 0;
  fallbackList.replaceChildren(
    ...result.fallbacks.map((fallback) => {
      const item = document.createElement("li");
      item.textContent = fallback.detail ? `${fallback.code}: ${fallback.detail}` : fallback.code;
      return item;
    }),
  );
  if (count === 0) {
    fallbackList.hidden = true;
    fallbackButton.setAttribute("aria-expanded", "false");
  }
  $("taken").textContent =
    result.takenFrom === "markup" ? "converted from markup" : `carried TeX from ${result.takenFrom}`;
  $("mode").textContent = result.display ? "display" : "inline";
  $("time").textContent = `${formatTime(result.time)} per conversion`;
}

fallbackButton.addEventListener("click", () => {
  const open = fallbackList.hidden;
  fallbackList.hidden = !open;
  fallbackButton.setAttribute("aria-expanded", String(open));
});

// Rendering

function loadScript(source) {
  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = source;
    script.onload = resolve;
    script.onerror = () => reject(new Error(`cannot load ${source}`));
    document.head.append(script);
  });
}

let katexReady = null;

function katexLoaded() {
  katexReady ??= loadScript("vendor/katex/katex.min.js");
  return katexReady;
}

// KaTeX in strict mode, as the render check runs it: everything KaTeX
// would only approximate is an error, except a character it does not
// know inside text.
function strict(code, message) {
  const unknownInText =
    code === "unknownSymbol" ||
    (code === "symbolNotInFont" && message.endsWith("and mode 'text'"));
  return unknownInText ? "ignore" : "error";
}

let mathjaxReady = null;

function mathjaxLoaded() {
  if (!mathjaxReady) {
    const base = new URL("vendor/", document.baseURI).href;
    window.MathJax = {
      loader: {
        versionWarnings: false,
        paths: { mathjax: `${base}mathjax`, fonts: base },
        load: ["[tex]/textmacros", "ui/safe"],
      },
      tex: {
        packages: { "[+]": ["textmacros"], "[-]": ["noundefined", "require"] },
        formatError(_jax, error) {
          throw error;
        },
      },
      // No context menu and no accessibility extensions, which would
      // start a speech worker.
      options: {
        enableMenu: false,
        menuOptions: {
          settings: { enrich: false, speech: false, braille: false, collapsible: false },
        },
      },
      startup: { typeset: false },
    };
    mathjaxReady = loadScript("vendor/mathjax/tex-chtml.js").then(() => window.MathJax.startup.promise);
  }
  return mathjaxReady;
}

let renderTicket = 0;

function showError(error) {
  const message = document.createElement("span");
  message.className = "error";
  message.textContent = String(error.message ?? error).split("\n")[0];
  rendered.replaceChildren(message);
}

async function renderLatex(tex, display) {
  const ticket = ++renderTicket;
  const which = renderer();
  $("render-caption").textContent =
    `LaTeX output, ${which === "katex" ? "KaTeX" : "MathJax"}, ${display ? "display" : "inline"} mode`;
  if (tex === "") {
    rendered.replaceChildren();
    return;
  }
  try {
    if (which === "katex") {
      await katexLoaded();
      if (ticket !== renderTicket) {
        return;
      }
      const target = document.createElement("span");
      window.katex.render(tex, target, { displayMode: display, throwOnError: true, strict, trust: false });
      rendered.replaceChildren(target);
    } else {
      rendered.replaceChildren(Object.assign(document.createElement("span"), { textContent: "loading MathJax…" }));
      await mathjaxLoaded();
      const { MathJax } = window;
      const node = await MathJax.tex2chtmlPromise(tex, { display });
      if (ticket !== renderTicket) {
        return;
      }
      rendered.replaceChildren(node);
      MathJax.startup.document.clear();
      MathJax.startup.document.updateDocument();
    }
  } catch (error) {
    if (ticket === renderTicket) {
      showError(error);
    }
  }
}

function renderNative(text) {
  const safe = safeMath(text, document);
  if (!safe) {
    native.replaceChildren();
    return;
  }
  const nodes = [safe.element];
  if (safe.content) {
    const note = document.createElement("span");
    note.className = "error";
    note.textContent = "Browsers draw presentation markup only; content markup shows as its text.";
    nodes.push(note);
    native.style.flexDirection = "column";
  } else {
    native.style.flexDirection = "";
  }
  native.replaceChildren(...nodes);
}

// Input editor

function updateGutter() {
  const lines = input.value.split("\n").length;
  gutter.textContent = Array.from({ length: lines }, (_, index) => index + 1).join("\n");
  $("lines").textContent = lines === 1 ? "1 line" : `${lines} lines`;
  gutter.scrollTop = input.scrollTop;
}

input.addEventListener("scroll", () => {
  gutter.scrollTop = input.scrollTop;
});

let pending = 0;

input.addEventListener("input", () => {
  updateGutter();
  syncExample();
  clearTimeout(pending);
  pending = setTimeout(convert, 60);
});

// Examples

for (const [index, entry] of EXAMPLES.entries()) {
  example.append(new Option(entry.name, String(index)));
}

function syncExample() {
  const index = EXAMPLES.findIndex((entry) => entry.mathml === input.value);
  example.value = index < 0 ? "" : String(index);
}

example.addEventListener("change", () => {
  const entry = EXAMPLES[Number(example.value)];
  if (!example.value || !entry) {
    return;
  }
  input.value = entry.mathml;
  if (entry.options) {
    setOptions({ ...options(), renderer: renderer(), ...entry.options });
  }
  updateGutter();
  convert();
});

form.addEventListener("change", (event) => {
  if (event.target === example) {
    return;
  }
  syncControls();
  convert();
});

document.querySelectorAll('input[name="renderer"]').forEach((radio) =>
  radio.addEventListener("change", () => {
    if (latest) {
      convert();
    }
  }),
);

form.addEventListener("submit", (event) => event.preventDefault());

// Copying

async function copyText(button, text) {
  const label = button.textContent;
  try {
    await navigator.clipboard.writeText(text);
    button.textContent = "copied";
  } catch {
    button.textContent = "copy failed";
  }
  setTimeout(() => {
    button.textContent = label;
  }, 1500);
}

for (const button of document.querySelectorAll("button[data-copy]")) {
  button.addEventListener("click", () => copyText(button, button.dataset.copy));
}
$("copy-output").addEventListener("click", () => copyText($("copy-output"), output.textContent));

// Sharing and reporting

function state() {
  return { input: input.value, ...options(), renderer: renderer() };
}

$("share").addEventListener("click", async () => {
  const fragment = await encode(state());
  history.replaceState(null, "", fragment);
  await copyText($("share"), location.href);
});

function optionLine(chosen) {
  const parts = [`target="${chosen.target}"`];
  if (chosen.target === "latex") {
    parts.push(`delimiters="${chosen.delimiters}"`, `prefer_carried_tex=${chosen.prefer_carried_tex ? "True" : "False"}`);
  }
  parts.push(`drop_labels=${chosen.drop_labels ? "True" : "False"}`);
  return parts.join(", ");
}

function updateReport(result) {
  const cut = result.text.length > REPORT_INPUT;
  const shown = cut ? `${result.text.slice(0, REPORT_INPUT)}\n<!-- input cut; the full input is in the playground link -->` : result.text;
  const parameters = new URLSearchParams({
    template: "wrong-conversion.yml",
    input: `${shown}\n\n<!-- options: ${optionLine(result.chosen)} -->`,
    output: result.output,
    version: `${version} (playground, commit ${commit})`,
  });
  $("report").href = `${REPOSITORY}/issues/new?${parameters}`;
}

// The report link carries the playground link, made when it is used.
$("report").addEventListener("click", async (event) => {
  if (!latest) {
    return;
  }
  event.preventDefault();
  const link = new URL(await encode(state()), location.href).href;
  const url = new URL($("report").href);
  const text = url.searchParams.get("input");
  url.searchParams.set("input", `${text}\n<!-- playground: ${link} -->`);
  window.open(url.href, "_blank", "noopener");
});

// Start

async function restore() {
  const restored = await decode(location.hash);
  if (restored instanceof Error) {
    $("state").textContent = `● the link could not be read: ${restored.message}`;
    return false;
  }
  if (!restored) {
    return false;
  }
  input.value = typeof restored.input === "string" ? restored.input : "";
  setOptions(restored);
  return true;
}

window.addEventListener("hashchange", async () => {
  if (await restore()) {
    updateGutter();
    syncExample();
    convert();
  }
});

document.addEventListener("themechange", () => {
  if (latest) {
    convert();
  }
});

await init();
if (!(await restore())) {
  input.value = EXAMPLES[0].mathml;
  setOptions(DEFAULTS);
}
updateGutter();
syncExample();
convert();
