// Rebuilds pasted MathML from an allowlist, so that the browser can draw
// the input next to the converted LaTeX.
//
// The input is parsed with DOMParser into an inert document: nothing in
// it runs, loads or renders. Only the first `math` element is kept, and
// it is copied element by element into new elements of the MathML
// namespace: elements named in ELEMENTS keep the attributes named in
// ATTRIBUTES; annotations and the raw-text elements of HTML are dropped
// with their content; every other element is replaced by its children.
// Text is copied as text nodes. The result therefore holds no script, no
// event handler, no link and no reference to another resource, whatever
// the input contains.

const NS = "http://www.w3.org/1998/Math/MathML";

const ELEMENTS = new Set([
  "math", "mi", "mn", "mo", "ms", "mtext", "mspace", "mrow", "mfrac", "msqrt", "mroot",
  "mstyle", "merror", "mpadded", "mphantom", "mfenced", "menclose", "msub", "msup", "msubsup",
  "munder", "mover", "munderover", "mmultiscripts", "mprescripts", "none", "mtable", "mtr",
  "mtd", "mlabeledtr", "semantics", "maction",
]);

const DROPPED = new Set([
  "annotation", "annotation-xml", "script", "style", "template", "iframe", "object", "embed",
  "noscript", "textarea", "title", "svg",
]);

const ATTRIBUTES = new Set([
  "display", "displaystyle", "scriptlevel", "mathvariant", "mathsize", "mathcolor",
  "mathbackground", "dir", "fence", "separator", "stretchy", "symmetric", "largeop",
  "movablelimits", "accent", "accentunder", "form", "lspace", "rspace", "minsize", "maxsize",
  "linethickness", "numalign", "denomalign", "bevelled", "notation", "open", "close",
  "separators", "width", "height", "depth", "voffset", "rowalign", "columnalign", "rowlines",
  "columnlines", "rowspacing", "columnspacing", "frame", "framespacing", "rowspan",
  "columnspan", "align", "subscriptshift", "superscriptshift",
]);

/** Content markup, which browsers do not draw. */
const CONTENT = new Set(["apply", "ci", "cn", "csymbol", "bind", "cs"]);

/** Nesting deeper than this is flattened to its text. */
const DEPTH = 256;

/** The name of an element without a namespace prefix such as `m:`. */
function nameOf(element) {
  const name = element.localName.toLowerCase();
  return name.slice(name.lastIndexOf(":") + 1);
}

function firstMath(document) {
  for (const element of document.getElementsByTagName("*")) {
    if (nameOf(element) === "math") {
      return element;
    }
  }
  return null;
}

function copyChildren(from, to, depth, found) {
  for (const child of from.childNodes) {
    for (const node of copy(child, to.ownerDocument, depth, found)) {
      to.append(node);
    }
  }
}

/** The safe copy of a node: none, one or several nodes. */
function copy(node, document, depth, found) {
  if (node.nodeType === Node.TEXT_NODE) {
    return [document.createTextNode(node.data)];
  }
  if (node.nodeType !== Node.ELEMENT_NODE) {
    return [];
  }
  const name = nameOf(node);
  if (DROPPED.has(name)) {
    return [];
  }
  if (CONTENT.has(name)) {
    found.content = true;
  }
  if (depth > DEPTH) {
    return [document.createTextNode(node.textContent)];
  }
  if (!ELEMENTS.has(name)) {
    const fragment = document.createDocumentFragment();
    copyChildren(node, fragment, depth + 1, found);
    return [fragment];
  }
  const element = document.createElementNS(NS, name);
  for (const attribute of node.attributes) {
    const key = attribute.localName.toLowerCase();
    if (ATTRIBUTES.has(key) && attribute.value.length <= 200) {
      element.setAttribute(key, attribute.value);
    }
  }
  copyChildren(node, element, depth + 1, found);
  return [element];
}

/**
 * The first `math` element of `source`, rebuilt for `document`, and
 * whether it holds content markup; `null` when there is none.
 */
export function safeMath(source, document) {
  const parsed = new DOMParser().parseFromString(source, "text/html");
  const math = firstMath(parsed);
  if (!math) {
    return null;
  }
  const found = { content: false };
  const [element] = copy(math, document, 0, found);
  return { element, content: found.content };
}
