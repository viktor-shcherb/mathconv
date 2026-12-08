---
title: LaTeX to MathML
description: Convert LaTeX formulas to presentation MathML that browsers
  draw natively, with document macros expanded, from Python or in the
  browser. Worked examples, the Python calls, measured coverage and
  speed, and known limits.
input: LaTeX
output: MathML
examples: latex-in-one-style aligned-equations macro-of-the-formula cases-in-latex
---
mathconv reads a LaTeX formula and writes it as presentation MathML, which Chrome, Edge, Firefox and Safari draw without a script: `\frac` becomes `mfrac`, `\mathbb{R}` the character `ℝ`, and an `aligned` environment an `mtable` whose columns keep their alignment.

## What the output looks like

The MathML target is for web pages and documents that show formulas with the browser's own math layout, and for tools that read MathML. The output targets MathML Core, the subset that browsers implement, and writes each part of the formula as one element.

- Styled letters are their Unicode characters, such as `𝐯` for `\mathbf{v}`, so they need no attribute.
- Function names are followed by function application, U+2061, for readers and screen readers.
- Operators carry attributes only where the formula sets them otherwise than the operator dictionary.
- Macros defined in the formula, or in a preamble given to the converter, are expanded first.

The [supported LaTeX](docs/guide/07-supported-latex.md) page lists what is read, and the [MathML output](docs/guide/13-mathml-output.md) page states every rule of the output with examples and which renderers draw the constructs outside MathML Core.

## Examples

Each example below was converted by the release of mathconv that this site runs, when the page was built.

{{examples}}

## In Python

Install the package with `pip install --pre mathconv`; it has prebuilt wheels for Linux, macOS and Windows and needs Python 3.10 or later. Pass `source="latex"` and `target="mathml"` to `mathconv.convert`, or make a `Converter` for them and convert lists with `convert_batch`, which releases the GIL while it works.

{{python}}

The `preamble` option takes the macro definitions of a document, read once for every formula of the converter, and `drop_labels` leaves out equation numbers. `Converter.result` also returns the display flag and the list of anything kept as written. The [conversion options](docs/guide/04-options.md) and the [Python API reference](docs/guide/02-python-api.md) cover the details.

{{javascript}}

## Coverage and speed

{{figures}}

## Known limits

- Each call converts one formula; finding the formulas in a LaTeX document is up to the caller.
- Commands and environments the reader does not know are kept as written and reported as fallbacks.
- Table lines, boxes, strikes and styled text use MathML 3 constructs that MathML Core renderers draw without the line, box or style.
- Until version 1.0, the output may change between releases; pin a version for reproducible output.
