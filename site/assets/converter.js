// The compact converters of the home page and the conversion pages. The
// page arrives with an example converted at build time; the WebAssembly
// module is loaded when the reader first edits the input or picks an
// example.

import "./copy.js";
import { converter, engineOptions, ready, renderable } from "./engine.js";
import { EXAMPLES } from "./examples.js";
import { renderLatex } from "./render.js";
import { link } from "./share.js";

function wire(section) {
  const { source, target } = section.dataset;
  const input = section.querySelector("textarea");
  const output = section.querySelector("pre");
  const rendered = section.querySelector(".math");
  const status = section.querySelector("[data-status]");
  const open = section.querySelector("[data-open]");
  let pending = 0;
  let ticket = 0;

  async function convert() {
    await ready();
    const chosen = { target };
    const result = converter(source, target, engineOptions(chosen, source, target)).result(input.value);
    output.textContent = result.output;
    const count = result.fallbacks.length;
    status.textContent = count === 0 ? "● fully converted" : `● ${count} ${count === 1 ? "fallback" : "fallbacks"}`;
    status.className = count === 0 ? "ok" : "partial";
    if (rendered) {
      const { tex, display } = renderable(input.value, source, chosen);
      const mine = ++ticket;
      renderLatex(rendered, tex, display, "katex", () => mine === ticket);
    }
  }

  input.addEventListener("input", () => {
    clearTimeout(pending);
    pending = setTimeout(convert, 60);
  });

  for (const button of section.querySelectorAll("button[data-example]")) {
    button.addEventListener("click", () => {
      const entry = EXAMPLES.find((candidate) => candidate.slug === button.dataset.example);
      if (entry) {
        input.value = entry.input;
        for (const other of section.querySelectorAll("button[data-example]")) {
          other.setAttribute("aria-pressed", String(other === button));
        }
        convert();
      }
    });
  }

  // The playground opens with this input and these formats, or with its
  // own start when the input is too long for a link.
  open.addEventListener("click", async (event) => {
    event.preventDefault();
    const page = new URL(open.getAttribute("href"), location.href).href;
    location.href = (await link({ input: input.value, source, target }, page)) ?? page;
  });
}

for (const section of document.querySelectorAll("[data-converter]")) {
  wire(section);
}
