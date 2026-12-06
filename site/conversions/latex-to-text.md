---
title: LaTeX to text
description: Convert LaTeX formulas to readable plain Unicode text, such as
  sqrt(x^2 + 1), with document macros expanded, for search indexes and
  language models. Worked examples, the Python calls, measured coverage
  and speed, and known limits.
input: LaTeX
output: text
examples: latex-in-one-style macro-of-the-formula cases-in-latex aligned-equations
---
mathconv writes a LaTeX formula as one line of plain Unicode text, with the notation people type in an email or a chat: `^` and `_` for scripts, `/` for fractions, `sqrt(…)` for roots, and `α` for `\alpha`. Reading the text gives the same formula without any LaTeX to render.

## What the output looks like

The text target is for places where formulas must be read as text: search indexes, the training text of language models, plain-text exports, and systems with no math renderer. Commands become their Unicode characters, and structure is written with as few parentheses as keep it unambiguous.

- Symbol commands become their characters: `\leq` is `≤`, `\mathbb{R}` is `ℝ`.
- Scripts use `^` and `_`, with parentheses around compound scripts: `x^(n+1)`.
- Fractions use `/`, with parentheses around compound numerators and denominators.
- Macros defined in the formula, or in a preamble given to the converter, are expanded first.

The [supported LaTeX](docs/guide/07-supported-latex.md) page lists what is read, and the [text output](docs/guide/12-text-output.md) states every rule of the output with examples.

## Examples

Each example below was converted by the release of mathconv that this site runs, when the page was built.

{{examples}}

## In Python

Install the package with `pip install --pre mathconv`; it has prebuilt wheels for Linux, macOS and Windows and needs Python 3.10 or later. Pass `source="latex"` and `target="text"` to `mathconv.convert`, or make a `Converter` for them and convert lists with `convert_batch`, which releases the GIL while it works.

{{python}}

The `preamble` option takes the macro definitions of a document, read once for every formula of the converter, and `drop_labels` leaves out equation numbers. `Converter.result` also returns the display flag and the list of anything kept as written. The [conversion options](docs/guide/04-options.md) and the [Python API reference](docs/guide/02-python-api.md) cover the details.

{{javascript}}

## Coverage and speed

{{figures}}

## Known limits

- Each call converts one formula; finding the formulas in a LaTeX document is up to the caller.
- Commands and environments the reader does not know are kept as written and reported as fallbacks.
- Plain text cannot show every layout: boxes, strikes and enclosures are written with names, and phantoms, which only take up space, are left out.
- Until version 1.0, the output may change between releases; pin a version for reproducible output.
