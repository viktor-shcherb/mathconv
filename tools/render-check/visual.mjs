// What MathJax draws for a formula, and how two drawings differ.
//
// MathJax renders TeX to SVG with each glyph as an inline path taken
// from its own font data, so a drawing is a pure function of the TeX,
// the display mode and the MathJax version. `flatten` reduces the SVG
// to the primitives it draws, each with the box its ink occupies, and
// `compare` pairs the primitives of two drawings. Lengths are in
// thousandths of an em, the unit of the SVG, and are reported in em.

const EM = 1000;

// A glyph's outline in glyph units, with the box of its control points.
// MathJax writes outlines with the absolute commands M, L, C and Z only.
const outlines = new Map();

function outline(path) {
  let found = outlines.get(path);
  if (found === undefined) {
    if (!/^[MLCZ0-9eE.,\s-]+$/.test(path)) throw new Error("unexpected path command");
    const numbers = path.match(/-?\d*\.?\d+(?:e-?\d+)?/g).map(Number);
    let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
    for (let i = 0; i + 1 < numbers.length; i += 2) {
      x0 = Math.min(x0, numbers[i]);
      x1 = Math.max(x1, numbers[i]);
      y0 = Math.min(y0, numbers[i + 1]);
      y1 = Math.max(y1, numbers[i + 1]);
    }
    found = { path, box: [x0, y0, x1, y1] };
    outlines.set(path, found);
  }
  return found;
}

// What identifies a glyph. A letter or digit is one outline, so two
// outlines of one character, such as an italic and an upright letter or
// a script and a roman capital, are two glyphs. Any other symbol,
// above all a delimiter or an operator, comes in several sizes whose
// outlines differ, so the character alone identifies it.
function identity(code, path) {
  const letterOrDigit = /^[\p{L}\p{N}]$/u.test(String.fromCodePoint(parseInt(code, 16)));
  return letterOrDigit ? `${code}:${path}` : code;
}

// Applies a transform attribute, a list of `translate` and `scale`
// calls, to the placement of the parent: a point p of the child is at
// scale * p + (x, y) in the parent's space.
function place(parent, transform) {
  let { x, y, sx, sy } = parent;
  if (!transform) return parent;
  for (const [, name, text] of transform.matchAll(/(translate|scale)\(([^)]*)\)/g)) {
    const [a, b = name === "scale" ? a : "0"] = text.split(/[ ,]+/);
    if (name === "translate") {
      x += sx * Number(a);
      y += sy * Number(b);
    } else {
      sx *= Number(a);
      sy *= Number(b);
    }
  }
  return { x, y, sx, sy };
}

// The primitives of the first `svg` below the container. A path is a
// glyph, identified by its character or outline, and a rectangle is a rule;
// both carry the box of their ink in the space of the viewBox, with the
// baseline at 0 and y growing downwards. Space draws nothing and leaves
// no primitive.
export function flatten(adaptor, container) {
  const svg = adaptor.childNodes(container).find((node) => adaptor.kind(node) === "svg");
  const [left, top, width, height] = adaptor.getAttribute(svg, "viewBox").split(" ").map(Number);
  const items = [];
  const visit = (node, placement) => {
    for (const child of adaptor.childNodes(node)) {
      const kind = adaptor.kind(child);
      if (kind === "path") {
        const path = adaptor.getAttribute(child, "d");
        if (!path) continue;
        const at = place(placement, adaptor.getAttribute(child, "transform"));
        const [x0, y0, x1, y1] = outline(path).box;
        const ys = [at.y + at.sy * y0, at.y + at.sy * y1];
        items.push({
          key: identity(adaptor.getAttribute(child, "data-c"), path),
          path,
          at,
          box: [at.x + at.sx * x0, Math.min(...ys), at.x + at.sx * x1, Math.max(...ys)],
        });
      } else if (kind === "rect") {
        const at = place(placement, adaptor.getAttribute(child, "transform"));
        const number = (name) => Number(adaptor.getAttribute(child, name) ?? 0);
        const xs = [at.x + at.sx * number("x"), at.x + at.sx * (number("x") + number("width"))];
        const ys = [at.y + at.sy * number("y"), at.y + at.sy * (number("y") + number("height"))];
        items.push({
          key: "rule",
          at,
          box: [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)],
        });
      } else if (kind === "g") {
        visit(child, place(placement, adaptor.getAttribute(child, "transform")));
      } else if (kind === "svg") {
        // A nested viewport, positioned by x and y and drawn at the
        // scale of its viewBox against its own size.
        const attribute = (name) => Number(adaptor.getAttribute(child, name) ?? 0);
        const box = (adaptor.getAttribute(child, "viewBox") ?? "").split(" ").map(Number);
        const k = box.length === 4 ? attribute("width") / box[2] : 1;
        const origin = place(placement, `translate(${attribute("x")},${attribute("y")}) scale(${k})`);
        visit(child, box.length === 4 ? place(origin, `translate(${-box[0]},${-box[1]})`) : origin);
      }
    }
  };
  visit(svg, { x: 0, y: 0, sx: 1, sy: 1 });
  return { frame: [left, top, left + width, top + height], items };
}

// Pairs the primitives of two drawings that draw the same character,
// or both a rule, in order of position. Returns how many primitives
// find no partner and the largest displacement in em, the largest
// distance between corresponding edges of the ink boxes of a pair or
// of the two frames. The frame includes the space that a formula
// leaves at its ends.
export function compare(a, b) {
  const groups = (drawing) => {
    const map = new Map();
    for (const item of drawing.items) {
      const list = map.get(item.key);
      if (list) list.push(item);
      else map.set(item.key, [item]);
    }
    return map;
  };
  const mine = groups(a);
  const theirs = groups(b);
  const order = (p, q) => p.box[0] - q.box[0] || p.box[1] - q.box[1];
  const distance = (p, q) => Math.max(...p.map((edge, i) => Math.abs(edge - q[i])));
  let unpaired = 0;
  let shift = distance(a.frame, b.frame);
  for (const key of new Set([...mine.keys(), ...theirs.keys()])) {
    const left = (mine.get(key) ?? []).sort(order);
    const right = (theirs.get(key) ?? []).sort(order);
    const common = Math.min(left.length, right.length);
    unpaired += left.length + right.length - 2 * common;
    for (let i = 0; i < common; i++) shift = Math.max(shift, distance(left[i].box, right[i].box));
  }
  return { items: [a.items.length, b.items.length], unpaired, shift: shift / EM };
}

// The primitives as SVG elements, in the space of the frame.
function elements(drawing) {
  return drawing.items
    .map(({ at, path, box }) =>
      path === undefined
        ? `<rect x="${box[0]}" y="${box[1]}" width="${box[2] - box[0]}" height="${box[3] - box[1]}"/>`
        : `<path transform="translate(${at.x} ${at.y}) scale(${at.sx} ${at.sy})" d="${path}"/>`,
    )
    .join("");
}

function sheet(frame, body, pixelsPerEm) {
  const [x0, y0, x1, y1] = frame;
  const k = pixelsPerEm / EM;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${x0} ${y0} ${x1 - x0} ${y1 - y0}" width="${Math.ceil((x1 - x0) * k)}" height="${Math.ceil((y1 - y0) * k)}">${body}</svg>`;
}

// The drawing as a standalone SVG at 32 pixels to the em.
export function svg(drawing) {
  return sheet(drawing.frame, `<g fill="currentColor">${elements(drawing)}</g>`, 32);
}

// Both drawings in one SVG, the first in red and the second in blue,
// so that what they share is dark.
export function overlay(a, b) {
  const frame = [0, 1, 2, 3].map((i) => (i < 2 ? Math.min : Math.max)(a.frame[i], b.frame[i]));
  const layers =
    `<g fill="#e5252a" opacity=".55">${elements(a)}</g>` +
    `<g fill="#1a6ee0" opacity=".55">${elements(b)}</g>`;
  return sheet(frame, `<g style="mix-blend-mode:multiply">${layers}</g>`, 32);
}
