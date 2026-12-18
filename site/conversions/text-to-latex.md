---
title: Text to LaTeX
description: Convert math typed as plain text, such as sqrt(a/b) <= x^2,
  to LaTeX that KaTeX and MathJax render, in one consistent style, from
  Python or in the browser. Worked examples, the Python calls, measured
  coverage and speed, and known limits.
input: text
output: LaTeX
examples: quadratic-formula-in-text cases-in-text matrix-in-text unicode-scripts
---
mathconv reads math typed as plain text, with `^` and `_` for scripts, `/` for fractions and `sqrt(…)` for roots, and writes it as LaTeX in one consistent style: `a/b` becomes `\frac{a}{b}`, `+-` becomes `\pm`, and `(a, b; c, d)` a `pmatrix`.

## What the output looks like

The text source reads the notation people type in an email, a chat or a plain-text file, and everything the text output of mathconv writes. Each construct of the text becomes the LaTeX command people use most for it, so formulas typed by hand can be rendered, compared and searched with formulas from LaTeX and MathML.

- Typed pairs become their commands: `<=` is `\leq`, `+-` is `\pm`, `->` is `\to`.
- `a/b` is a fraction, `\frac{a}{b}`, and `a / b`, with spaces, is the slash operator.
- `sqrt(x)`, `root(3, x)`, `binom(n, k)` and `hat(x)` become `\sqrt{x}`, `\sqrt[3]{x}`, `\binom{n}{k}` and `\hat{x}`.
- Unicode letters and script characters become commands and scripts: `α` is `\alpha`, `y₁₂` is `y_{12}`.
- A `;` inside brackets separates matrix rows, and an unclosed `{` with rows becomes `cases`.

The [supported text](docs/guide/08-supported-text.md) page lists what is read, and the [LaTeX output style](docs/guide/12-latex-style.md) states every rule of the output with examples.

## Examples

Each example below was converted by the release of mathconv that this site runs, when the page was built.

{{examples}}

## In Python

Install the package with `pip install --pre mathconv`; it has prebuilt wheels for Linux, macOS and Windows and needs Python 3.10 or later. Pass `source="text"` and `target="latex"` to `mathconv.convert`, or make a `Converter` for them and convert lists with `convert_batch`, which releases the GIL while it works.

{{python}}

The `delimiters` option puts `$…$` or `\(…\)` around the output; the text source takes no options of its own. `Converter.result` also returns the display flag and the list of fallbacks. The [conversion options](docs/guide/04-options.md) and the [Python API reference](docs/guide/02-python-api.md) cover the details.

{{javascript}}

## Coverage and speed

{{figures}}

## Known limits

- Each call converts one formula; finding the formulas in a text is up to the caller.
- A `/` divides the items next to it: `n(n+1)/6` is `n\frac{n + 1}{6}`, so a compound numerator needs its parentheses, `(n(n+1))/6`.
- Large operators are read by their characters, `∑` and `∫`; `sum` reads as three letters, and so does a two-word name such as `limsup` typed without its space.
- Brackets that do not pair, and vertical bars, which pair by their context, can read otherwise than the writer meant.
- Until version 1.0, the output may change between releases; pin a version for reproducible output.
