---
title: MathML to LaTeX
description: Convert MathML to LaTeX that KaTeX and MathJax render, in one
  consistent style, from Python or in the browser. Worked examples, the
  Python calls for single formulas and batches, measured coverage and
  speed, and known limits.
input: MathML
output: LaTeX
style: docs/guide/10-latex-style.md
examples: quadratic-formula sum-with-limits matrix-in-parentheses cases subscripts-primes-and-accents content-mathml
---
mathconv turns a MathML formula into the LaTeX a careful author would type: `\frac`, `\sqrt`, `\sum_{k=1}^n`, `\begin{pmatrix}`, with one spelling for each construct whichever tool wrote the MathML. Every output is accepted by KaTeX and MathJax.

## What the output looks like

MathML describes a formula as a tree of elements: `mfrac` for a fraction, `msup` for a superscript, `mtable` for a matrix. mathconv reads that tree, repairs broken markup, and writes each construct with the command people use most for it. Two documents that encode the same formula differently, say one with `mfenced` and one with `mo` brackets, give the same LaTeX, so the output can be compared, deduplicated and searched.

Some rules that shape the output:

- Spacing around operators follows the MathML operator dictionary, so `a+b=c` comes out as `a + b = c`.
- Brackets get `\left` and `\right` only around tall content, such as a fraction.
- Function names use their command, `\sin`, `\lim`, or `\operatorname` for the others.
- A matrix becomes `pmatrix`, `bmatrix` or another environment chosen from its fences, a piecewise definition becomes `cases`, and equation numbers become `\tag`.
- Content MathML, the markup that describes meaning rather than layout, is written in the notation of hand-written mathematics.

The [LaTeX output style](docs/guide/10-latex-style.md) section of the documentation states every rule with examples.

## Examples

Each example below was converted by the release of mathconv that this site runs, when the page was built.

{{examples}}

## In Python

Install the package with `pip install --pre mathconv`; it has prebuilt wheels for Linux, macOS and Windows and needs Python 3.10 or later. `mathconv.convert` takes one formula as a string. For many formulas, a `Converter` keeps the options and `convert_batch` converts a list in one call, which releases the GIL while it works.

{{python}}

The `delimiters` option wraps each formula in `$…$` or `\(…\)`, in the display form for display formulas. `prefer_carried_tex` returns the TeX a formula already carries in an annotation or `alttext` instead of converting the markup, and `drop_labels` leaves out equation numbers. `Converter.result` also returns the display flag and the list of anything that could not be converted. The [conversion options](docs/guide/04-options.md) and the [Python API reference](docs/guide/02-python-api.md) cover the details.

{{javascript}}

## Coverage and speed

{{figures}}

## Known limits

- Each call converts the first `math` element of its input; finding the formulas in an HTML or XML document is up to the caller.
- Elementary math layout (`mstack`, `mlongdiv`) and `mglyph` images have no LaTeX equivalent here; their text is kept and the result reports a fallback.
- A character with no LaTeX command is written inside `\text{}`. KaTeX's strict mode may reject some of these characters, though its default mode and MathJax accept them.
- Carried TeX returned with `prefer_carried_tex` is the author's own and is passed on unchecked.
- Until version 1.0, the output may change between releases; pin a version for reproducible output.
