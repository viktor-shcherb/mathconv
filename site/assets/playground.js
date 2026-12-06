// The playground: converts the input with the WebAssembly build of
// mathconv on every change and shows the output, the rendered LaTeX, the
// browser's own drawing of MathML input and the details of the result.
// The choice of source format is on the page when the engine reads more
// than MathML.

import { confirm, copy } from "./copy.js";
import { converter, engineOptions, ready, renderable } from "./engine.js";
import { EXAMPLES } from "./examples.js";
import { renderLatex, renderNative } from "./render.js";
import { LIMIT, decode, link } from "./share.js";

const REPOSITORY = "https://github.com/viktor-shcherb/mathconv";
const DEFAULTS = {
  source: "mathml",
  target: "latex",
  delimiters: "none",
  prefer_carried_tex: false,
  drop_labels: false,
  renderer: "katex",
};
/** The longest playground link that a report carries. */
const REPORT_LINK = 4000;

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
    source: data.get("source") ?? DEFAULTS.source,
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
  for (const name of ["source", "target", "delimiters", "renderer"]) {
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

/** The names of the formats as the captions write them. */
const NAMES = { mathml: "MathML", latex: "LaTeX", text: "text" };

/**
 * Options of the `latex` target are disabled for the `text` target, and
 * options of MathML input for other input. The browser draws MathML
 * input only.
 */
function syncControls() {
  const { source, target } = options();
  for (const element of form.querySelectorAll("[data-for], [data-from]")) {
    const off =
      (element.dataset.for && element.dataset.for !== target) ||
      (element.dataset.from && element.dataset.from !== source);
    for (const control of element.querySelectorAll("input")) {
      control.disabled = Boolean(off);
    }
  }
  $("input-title").textContent = `Input · ${NAMES[source]}`;
  $("output-title").textContent = `Output · ${NAMES[target]}`;
  $("native-column").hidden = source !== "mathml";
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
let renderTicket = 0;

function convert() {
  const chosen = options();
  const text = input.value;
  const main = converter(chosen.source, chosen.target, engineOptions(chosen, chosen.source, chosen.target));
  const result = main.result(text);
  latest = {
    text,
    chosen,
    output: result.output,
    display: result.display,
    takenFrom: result.takenFrom,
    fallbacks: result.fallbacks,
    time: timeOf(main, text),
  };
  output.textContent = result.output;
  showStatus(latest);
  updateReport();
  const { tex, display } = renderable(text, chosen.source, chosen);
  const which = renderer();
  $("render-caption").textContent = `LaTeX output, ${display ? "display" : "inline"} mode`;
  const ticket = ++renderTicket;
  renderLatex(rendered, tex, display, which, () => ticket === renderTicket);
  if (chosen.source === "mathml") {
    renderNative(native, text);
  }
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

for (const entry of EXAMPLES) {
  example.append(new Option(entry.name, entry.slug));
}

function syncExample() {
  const source = options().source;
  const entry = EXAMPLES.find((candidate) => candidate.input === input.value && candidate.source === source);
  example.value = entry ? entry.slug : "";
}

function showExample(entry) {
  input.value = entry.input;
  setOptions({ ...options(), renderer: renderer(), source: entry.source, ...entry.options });
  updateGutter();
  syncExample();
  convert();
}

example.addEventListener("change", () => {
  const entry = EXAMPLES.find((candidate) => candidate.slug === example.value);
  if (entry) {
    showExample(entry);
  }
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

// Sharing and reporting

function state() {
  return { input: input.value, ...options(), renderer: renderer() };
}

/** The address of the playground, without a state. */
function page() {
  return location.href.split("#")[0];
}

const share = $("share");
const shareBox = $("share-box");
const shareMessage = $("share-message");
const shareUrl = $("share-url");

/** Shows `message`, and `url` selected for copying by hand, under the share button. */
function showShareBox(message, url) {
  shareMessage.textContent = message;
  shareUrl.hidden = !url;
  shareUrl.value = url ?? "";
  const place = share.getBoundingClientRect();
  shareBox.style.top = `${Math.round(place.bottom + 8)}px`;
  shareBox.style.right = `${Math.max(16, Math.round(document.documentElement.clientWidth - place.right))}px`;
  if (shareBox.showPopover) {
    shareBox.showPopover();
  } else {
    shareBox.hidden = false;
  }
  if (url) {
    shareUrl.focus();
    shareUrl.select();
  }
}

// Share copies a link that reproduces the playground and puts it in the
// address bar, so that reloading keeps the state.
share.addEventListener("click", async () => {
  const url = await link(state(), page());
  if (!url) {
    confirm(share, "Too long to share");
    showShareBox(
      `This input is too long to share as a link: links stay under ${LIMIT.toLocaleString("en")} characters. ` +
        "Shorten the input, or share it as a file.",
    );
    return;
  }
  history.replaceState(null, "", url);
  if (await copy(url)) {
    confirm(share, "Link copied");
  } else {
    showShareBox("Copy this link to share the playground as it is:", url);
  }
});

function optionLine(chosen) {
  const parts = [`source="${chosen.source}"`, `target="${chosen.target}"`];
  if (chosen.target === "latex") {
    parts.push(`delimiters="${chosen.delimiters}"`);
    if (chosen.source === "mathml") {
      parts.push(`prefer_carried_tex=${chosen.prefer_carried_tex ? "True" : "False"}`);
    }
  }
  parts.push(`drop_labels=${chosen.drop_labels ? "True" : "False"}`);
  return parts.join(", ");
}

/**
 * The address of a new issue that reports `result`, with the playground
 * link when there is one. GitHub refuses long addresses, so the input and
 * the output are cut, the longer first, until the address fits.
 */
function reportAddress(result, playground) {
  let text = result.text;
  let converted = result.output;
  let cut = false;
  for (;;) {
    const notes = [`options: ${optionLine(result.chosen)}`];
    if (playground) {
      notes.push(`playground: ${playground}`);
    }
    if (cut) {
      notes.push(playground ? "cut to fit; the playground link has everything" : "cut to fit");
    }
    const parameters = new URLSearchParams({
      template: "wrong-conversion.yml",
      input: `${text}\n\n${notes.map((note) => `<!-- ${note} -->`).join("\n")}`,
      output: converted,
      version: `${version} (playground, commit ${commit})`,
    });
    const address = `${REPOSITORY}/issues/new?${parameters}`;
    if (address.length <= LIMIT || (text.length === 0 && converted.length === 0)) {
      return address;
    }
    cut = true;
    if (text.length >= converted.length) {
      text = text.slice(0, Math.floor(text.length * 0.8));
    } else {
      converted = converted.slice(0, Math.floor(converted.length * 0.8));
    }
  }
}

let reportTicket = 0;

/** Points the report link at an issue about the latest result. */
async function updateReport() {
  const mine = ++reportTicket;
  const result = latest;
  const url = await link(state(), page());
  if (mine === reportTicket) {
    $("report").href = reportAddress(result, url && url.length <= REPORT_LINK ? url : null);
  }
}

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

// Back and forward move between shared states; the address without one
// is the first example with the default options.
window.addEventListener("hashchange", async () => {
  if (!(await restore())) {
    if (location.hash !== "") {
      return;
    }
    input.value = EXAMPLES[0].input;
    setOptions(DEFAULTS);
  }
  updateGutter();
  syncExample();
  convert();
});

document.addEventListener("themechange", () => {
  if (latest) {
    convert();
  }
});

await ready();
if (!(await restore())) {
  setOptions(DEFAULTS);
}
updateGutter();
syncExample();
convert();
