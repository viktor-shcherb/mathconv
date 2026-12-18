---
title: Text to MathML
description: Convert math typed as plain text, such as sqrt(a/b) <= x^2,
  to presentation MathML that browsers draw natively, from Python or in
  the browser. Worked examples, the Python calls, measured coverage and
  speed, and known limits.
input: text
output: MathML
examples: quadratic-formula-in-text matrix-in-text cases-in-text unicode-scripts
---
mathconv reads math typed as plain text and writes it as presentation MathML, which Chrome, Edge, Firefox and Safari draw without a script: `a/b` becomes `mfrac`, `x_i^2` an `msubsup`, and `(a, b; c, d)` an `mtable` in parentheses.

## What the output looks like

The MathML target is for web pages and documents that show formulas with the browser's own math layout, and for tools that read MathML. The output targets MathML Core, the subset that browsers implement, and writes each part of the formula as one element.

- Typed pairs become their characters: `<=` is `≤`, `+-` is `±`, `->` is `→`.
- `sqrt(x)` is `msqrt`, `root(3, x)` is `mroot`, and `binom(n, k)` an `mfrac` without a line in parentheses.
- Function names are followed by function application, U+2061, for readers and screen readers.
- A `;` inside brackets separates the rows of an `mtable`, and an unclosed `{` with rows is a table of cases after a `{`.

The [supported text](docs/guide/08-supported-text.md) page lists what is read, and the [MathML output](docs/guide/14-mathml-output.md) page states every rule of the output with examples and which renderers draw the constructs outside MathML Core.

## Examples

Each example below was converted by the release of mathconv that this site runs, when the page was built.

{{examples}}

## In Python

Install the package with `pip install --pre mathconv`; it has prebuilt wheels for Linux, macOS and Windows and needs Python 3.10 or later. Pass `source="text"` and `target="mathml"` to `mathconv.convert`, or make a `Converter` for them and convert lists with `convert_batch`, which releases the GIL while it works.

{{python}}

The text source and the MathML target take no options. `Converter.result` also returns the display flag and the list of fallbacks. The [conversion options](docs/guide/04-options.md) and the [Python API reference](docs/guide/02-python-api.md) cover the details.

{{javascript}}

## Coverage and speed

{{figures}}

## Known limits

- Each call converts one formula; finding the formulas in a text is up to the caller.
- A `/` divides the items next to it, so a compound numerator needs its parentheses: `(n(n+1))/6`.
- Large operators are read by their characters, `∑` and `∫`; `sum` reads as three letters, and so does a two-word name such as `limsup` typed without its space.
- Brackets that do not pair, and vertical bars, which pair by their context, can read otherwise than the writer meant.
- Until version 1.0, the output may change between releases; pin a version for reproducible output.
