---
title: MathML to MathML
description: Normalise MathML from any tool to presentation MathML that
  browsers draw natively, with content MathML written as presentation,
  from Python or in the browser. Worked examples, the Python calls,
  measured coverage and speed, and known limits.
input: MathML
output: MathML
examples: quadratic-formula sum-with-limits matrix-in-parentheses cases subscripts-primes-and-accents content-mathml
---
mathconv reads MathML from any tool and writes it again as presentation MathML in one form: the same formula gives the same markup whichever tool wrote it, content MathML becomes presentation MathML, and broken markup is repaired.

## What the output looks like

The MathML target is for web pages and documents that show formulas with the browser's own math layout. The output targets MathML Core, the subset that Chrome, Edge, Firefox and Safari implement, and writes each part of the formula as one element.

- An `mrow` groups items only where an element takes one argument or a fence needs one.
- Styled letters are their Unicode characters, so `mathvariant` appears only where no such character exists.
- Function names are followed by function application, U+2061, for readers and screen readers.
- Operators carry attributes only where they differ from the operator dictionary, and namespace prefixes are dropped.

The [supported MathML](docs/guide/06-supported-mathml.md) page lists what is read, and the [MathML output](docs/guide/13-mathml-output.md) page states every rule of the output with examples and which renderers draw the constructs outside MathML Core.

## Examples

Each example below was converted by the release of mathconv that this site runs, when the page was built.

{{examples}}

## In Python

Install the package with `pip install --pre mathconv`; it has prebuilt wheels for Linux, macOS and Windows and needs Python 3.10 or later. Pass `target="mathml"` to `mathconv.convert`, or make a `Converter` for the MathML target and convert lists with `convert_batch`, which releases the GIL while it works.

{{python}}

The option `drop_labels` leaves out equation numbers. `Converter.result` also returns the display flag and the list of anything that could not be converted. The [conversion options](docs/guide/04-options.md) and the [Python API reference](docs/guide/02-python-api.md) cover the details.

{{javascript}}

## Coverage and speed

{{figures}}

## Known limits

- Each call converts the first `math` element of its input; finding the formulas in an HTML or XML document is up to the caller.
- Elementary math layout (`mstack`, `mlongdiv`) and `mglyph` images keep their text and the result reports a fallback.
- Table lines, boxes, strikes and styled text use MathML 3 constructs that MathML Core renderers draw without the line, box or style.
- Until version 1.0, the output may change between releases; pin a version for reproducible output.
