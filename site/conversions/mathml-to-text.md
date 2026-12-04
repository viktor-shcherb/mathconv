---
title: MathML to text
description: Convert MathML formulas to readable plain Unicode text, such as
  sqrt(x^2 + 1), for search indexes, language models and screen-free
  contexts. Worked examples, the Python calls, measured coverage and
  speed, and known limits.
input: MathML
output: text
style: docs/guide/11-text-output.md
examples: quadratic-formula sum-with-limits subscripts-primes-and-accents matrix-in-parentheses cases content-mathml
---
mathconv writes a MathML formula as one line of plain Unicode text, with the notation people type in an email or a chat: `^` and `_` for scripts, `/` for fractions, `sqrt(…)` for roots. Reading the text gives the same formula as the input, without any markup to render.

## What the output looks like

The text target is for places where formulas must be read as text: search indexes, the training text of language models, plain-text exports, and systems with no math renderer. Characters are kept as Unicode, so `α`, `∑` and `≤` stay themselves, and structure is written with as few parentheses as keep it unambiguous.

- Scripts use `^` and `_`, with parentheses around compound scripts: `x^(n + 1)`.
- Fractions use `/`, with parentheses around compound numerators and denominators.
- Roots are `sqrt(x)` and `root(n, x)`; binomial coefficients are `binom(n, k)`.
- Matrices and tables are written in rows, and limits of sums and integrals as scripts.
- Content MathML is written in ordinary notation, as `(a + b)^2` for a power of a sum.

The [text output](docs/guide/11-text-output.md) section of the documentation states every rule with examples. The text writer has no options and writes no delimiters.

## Examples

Each example below was converted by the release of mathconv that this site runs, when the page was built.

{{examples}}

## In Python

Install the package with `pip install --pre mathconv`; it has prebuilt wheels for Linux, macOS and Windows and needs Python 3.10 or later. Pass `target="text"` to `mathconv.convert`, or make a `Converter` for the text target and convert lists with `convert_batch`, which releases the GIL while it works.

{{python}}

The option `drop_labels` leaves out equation numbers. `Converter.result` also returns the display flag and the list of anything that could not be converted. The [conversion options](docs/guide/04-options.md) and the [Python API reference](docs/guide/02-python-api.md) cover the details.

{{javascript}}

## Coverage and speed

{{figures}}

## Known limits

- Each call converts the first `math` element of its input; finding the formulas in an HTML or XML document is up to the caller.
- Plain text cannot show every layout: boxes, strikes and enclosures are written with names, and phantoms, which only take up space, are left out.
- Elementary math layout (`mstack`, `mlongdiv`) and `mglyph` images keep their text and the result reports a fallback.
- Until version 1.0, the output may change between releases; pin a version for reproducible output.
