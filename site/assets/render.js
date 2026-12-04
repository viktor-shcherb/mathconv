// Draws LaTeX with KaTeX or MathJax, and MathML as the browser draws it.
// Both renderers come from `vendor/` and are loaded on first use.

import { safeMath } from "./sanitize.js";

const VENDOR = new URL("./vendor/", import.meta.url).href;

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
  katexReady ??= loadScript(`${VENDOR}katex/katex.min.js`);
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
    window.MathJax = {
      loader: {
        versionWarnings: false,
        paths: { mathjax: `${VENDOR}mathjax`, fonts: VENDOR },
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
    mathjaxReady = loadScript(`${VENDOR}mathjax/tex-chtml.js`).then(() => window.MathJax.startup.promise);
  }
  return mathjaxReady;
}

function errorNode(error) {
  const message = document.createElement("span");
  message.className = "error";
  message.textContent = String(error.message ?? error).split("\n")[0];
  return message;
}

/**
 * Renders `tex` into `target` with `renderer`, `katex` or `mathjax`.
 * `current` tells whether this rendering is still wanted when the
 * renderer has loaded; a newer one may have started meanwhile.
 */
export async function renderLatex(target, tex, display, renderer, current = () => true) {
  if (tex === "") {
    target.replaceChildren();
    return;
  }
  try {
    if (renderer === "katex") {
      await katexLoaded();
      if (!current()) {
        return;
      }
      const node = document.createElement("span");
      window.katex.render(tex, node, { displayMode: display, throwOnError: true, strict, trust: false });
      target.replaceChildren(node);
    } else {
      target.replaceChildren(Object.assign(document.createElement("span"), { textContent: "loading MathJax…" }));
      await mathjaxLoaded();
      const { MathJax } = window;
      const node = await MathJax.tex2chtmlPromise(tex, { display });
      if (!current()) {
        return;
      }
      target.replaceChildren(node);
      MathJax.startup.document.clear();
      MathJax.startup.document.updateDocument();
    }
  } catch (error) {
    if (current()) {
      target.replaceChildren(errorNode(error));
    }
  }
}

/** Draws the MathML `text` into `target` from its sanitised copy. */
export function renderNative(target, text) {
  const safe = safeMath(text, document);
  if (!safe) {
    target.replaceChildren();
    return;
  }
  const nodes = [safe.element];
  if (safe.content) {
    const note = document.createElement("span");
    note.className = "error";
    note.textContent = "Browsers draw presentation markup only; content markup shows as its text.";
    nodes.push(note);
    target.style.flexDirection = "column";
  } else {
    target.style.flexDirection = "";
  }
  target.replaceChildren(...nodes);
}
