---
title: Text to text
description: Normalise math typed as plain text, such as sqrt(a/b) <= x^2,
  to one spelling with Unicode symbols and the text output's own spacing,
  for search indexes and deduplication. Worked examples, the Python calls,
  measured coverage and speed, and known limits.
input: text
output: text
examples: quadratic-formula-in-text unicode-scripts cases-in-text matrix-in-text
---
mathconv reads math typed as plain text and writes it again in the one spelling of the text output: `a+b` and `a + b` both come back as `a + b`, `<=` as `≤`, and `y₁₂` as `y_12`.

## What the output looks like

The text target is for places where formulas must be read as text: search indexes, the training text of language models, plain-text exports, and systems with no math renderer. Formulas that differ only in how they were typed give the same output, so they can be compared and deduplicated.

- Spacing is the text output's own: the spacing of the input is not kept.
- Typed pairs become their characters: `<=` is `≤`, `+-` is `±`, `->` is `→`.
- Script characters become `^` and `_`: `y₁₂` is `y_12`.
- Structure is written with as few parentheses as keep it unambiguous.

The [supported text](docs/guide/08-supported-text.md) page lists what is read, and the [text output](docs/guide/13-text-output.md) states every rule of the output with examples.

## Examples

Each example below was converted by the release of mathconv that this site runs, when the page was built.

{{examples}}

## In Python

Install the package with `pip install --pre mathconv`; it has prebuilt wheels for Linux, macOS and Windows and needs Python 3.10 or later. Pass `source="text"` and `target="text"` to `mathconv.convert`, or make a `Converter` for them and convert lists with `convert_batch`, which releases the GIL while it works.

{{python}}

The text source and the text target take no options. `Converter.result` also returns the display flag and the list of fallbacks. The [conversion options](docs/guide/04-options.md) and the [Python API reference](docs/guide/02-python-api.md) cover the details.

{{javascript}}

## Coverage and speed

{{figures}}

## Known limits

- Each call converts one formula; finding the formulas in a text is up to the caller.
- A `/` divides the items next to it: `n(n+1)/6` comes back as `n((n + 1)/6)`, so a compound numerator needs its parentheses.
- Large operators are read by their characters, `∑` and `∫`; `sum` reads as three letters, and so does a two-word name such as `limsup` typed without its space.
- Brackets that do not pair, and vertical bars, which pair by their context, can read otherwise than the writer meant.
- Until version 1.0, the output may change between releases; pin a version for reproducible output.
