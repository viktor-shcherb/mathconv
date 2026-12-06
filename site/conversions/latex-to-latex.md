---
title: LaTeX to LaTeX
description: Normalise LaTeX formulas to one consistent style that KaTeX and
  MathJax render, with document macros expanded, from Python or in the
  browser. Worked examples, the Python calls, measured coverage and
  speed, and known limits.
input: LaTeX
output: LaTeX
examples: latex-in-one-style aligned-equations macro-of-the-formula cases-in-latex
---
mathconv reads a LaTeX formula and writes it again in one style: `\leq` for `\le`, `\frac{1}{2}` for `\frac12`, the spacing of each operator, and the macros of the formula or its document expanded. Formulas that differ only in how they were typed give the same LaTeX.

## What the output looks like

Authors and tools spell the same formula in many ways. mathconv reads the formula into the same tree that MathML input gives, then writes that tree with the command people use most for each construct, so the output can be compared, deduplicated and searched, and renders in KaTeX and MathJax.

Some rules that shape the output:

- Each symbol has one spelling, such as `\leq`, `\neq` and `\to`, and spacing follows the TeX class of each symbol, so `a+b=c` comes out as `a + b = c`.
- Arguments are braced where LaTeX needs them and only there: `\frac{1}{2}`, `x_1^2`.
- Macros defined in the formula, or in a preamble given to the converter, are expanded.
- `\ce` and `\pu` of mhchem, and commands the reader does not know, are kept as written.
- The delimiters of the input, `$…$`, `\[…\]` or a display environment such as `equation`, set the display flag, and the `delimiters` option writes the output's own.

The [supported LaTeX](docs/guide/07-supported-latex.md) page lists what is read, and the [LaTeX output style](docs/guide/11-latex-style.md) states every rule of the output with examples.

## Examples

Each example below was converted by the release of mathconv that this site runs, when the page was built.

{{examples}}

## In Python

Install the package with `pip install --pre mathconv`; it has prebuilt wheels for Linux, macOS and Windows and needs Python 3.10 or later. Pass `source="latex"` to `mathconv.convert`, or make a `Converter` for LaTeX input and convert lists with `convert_batch`, which releases the GIL while it works.

{{python}}

The `preamble` option takes the macro definitions of a document, read once for every formula of the converter. `delimiters` wraps each formula in `$…$` or `\(…\)`, and `drop_labels` leaves out equation numbers. `Converter.result` also returns the display flag and the list of anything kept as written. The [conversion options](docs/guide/04-options.md) and the [Python API reference](docs/guide/02-python-api.md) cover the details.

{{javascript}}

## Coverage and speed

{{figures}}

## Known limits

- Each call converts one formula; finding the formulas in a LaTeX document is up to the caller.
- Commands and environments the reader does not know are kept as written and reported as fallbacks; renderers that know them still draw them.
- Definitions that use `@` as a letter, the internals of packages, are left out.
- `\label` is dropped, and `\limits` after a function name such as `\max` in an inline formula is not kept.
- Until version 1.0, the output may change between releases; pin a version for reproducible output.
