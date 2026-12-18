<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://mathconv.dev/logo/lockup-dark.svg">
    <img alt="mathconv" src="https://mathconv.dev/logo/lockup-light.svg" width="186" height="48">
  </picture>
</h1>

mathconv converts math formulas from MathML, the markup that web pages,
e-books and journal articles use for mathematics, into LaTeX, the
notation most people use to type mathematics, or into plain text. It
also reads LaTeX, to write it in one consistent style, and plain text,
such as its own text output. It is a Python package and an npm package
with its core written in Rust.

```xml
<math>
  <msqrt>
    <msup><mi>x</mi><mn>2</mn></msup>
    <mo>+</mo>
    <mn>1</mn>
  </msqrt>
</math>
```

becomes `\sqrt{x^2 + 1}` in LaTeX and `sqrt(x^2 + 1)` as text.

mathconv is made for converting formulas in bulk: preparing text for
training language models, search indexing, accessibility tools,
migrating documents, and any other work where formulas taken from web
pages, articles or e-books need to become LaTeX. Try it in the browser
at [mathconv.dev](https://mathconv.dev/).

- **One style:** a formula gives the same LaTeX whichever tool wrote its MathML or its LaTeX.
- **Renders:** KaTeX and MathJax, the common web renderers, accept every output.
- **Fast:** <!-- speed:start -->about 580,000 typical formulas a second through `convert_batch`, 600,000 in the Rust core, on one core of a GitHub-hosted runner ([measured](https://mathconv.dev/docs/guide/performance/) on 2026-12-17)<!-- speed:end -->.
- **Nothing silently lost:** broken markup is repaired, and anything left unconverted is kept as text and reported.

## Installation

```sh
pip install --pre mathconv
```

mathconv needs Python 3.10 or later and has prebuilt wheels for Linux,
macOS and Windows; `--pre` is needed while only pre-releases are
published. mathconv is in early development: until 1.0, output and API
can change between releases, so pin a version if you need reproducible
output ([changelog](https://github.com/viktor-shcherb/mathconv/blob/main/CHANGELOG.md)).

For JavaScript and TypeScript, in Node.js, Deno, bundlers and browsers,
mathconv is on npm as a WebAssembly build with the same
output ([JavaScript API](https://mathconv.dev/docs/guide/javascript-api/)):

```sh
npm install @mathconv/mathconv
```

## Usage

```python
import mathconv

mathml = "<math><msqrt><msup><mi>x</mi><mn>2</mn></msup><mo>+</mo><mn>1</mn></msqrt></math>"
mathconv.convert(mathml)
# '\\sqrt{x^2 + 1}'
mathconv.convert(mathml, target="text")
# 'sqrt(x^2 + 1)'
```

Each call takes one formula, in presentation markup (how it looks),
content markup (what it means) or a mix, as found in web pages and XML
documents; finding the formulas in a page is up to the caller. A
`Converter` keeps options, converts lists and returns details:

```python
converter = mathconv.Converter(delimiters="dollar")  # wrap each formula in $ signs
converter.convert_batch(["<math><mi>a</mi></math>", '<math display="block"><mi>b</mi></math>'])
# ['$a$', '$$b$$']
result = converter.result("<math><mi>E</mi><mo>=</mo><mi>m</mi><msup><mi>c</mi><mn>2</mn></msup></math>")
result.output, result.fallbacks  # ('$E = mc^2$', []): fallbacks lists anything left unconverted
```

With `source="latex"`, the input is one LaTeX formula, bare or in its
delimiters, and `preamble` gives the macro definitions of its document:

```python
converter = mathconv.Converter(source="latex", preamble=r"\newcommand{\R}{\mathbb{R}}")
converter.convert(r"$x \le \frac12, x \in \R$")
# 'x \\leq \\frac{1}{2}, x \\in \\mathbb{R}'
```

With `source="text"`, the input is math typed as plain text, as the
text output writes it:

```python
mathconv.convert("sqrt(x^2 + 1) <= 1/2", source="text")
# '\\sqrt{x^2 + 1} \\leq \\frac{1}{2}'
```

## Quality

The [mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus)
holds about 3.5 million public formulas in six formats, 277,706 of them
MathML, from openly licensed articles, textbooks, question-and-answer
sites, Wikipedia and common converters
([how this is measured](https://mathconv.dev/docs/internals/testing/#corpus-evaluation)).

<!-- coverage:start -->

### LaTeX output

| From | Formulas | Fully converted | Accepted by KaTeX | Accepted by MathJax | Idempotent | Looks like author's LaTeX | Looks like normalised LaTeX | Formulas a second |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mathml | 19,820 | 99.1% | 100.0% | 100.0% | 99.3% | 88.8% | 77.3% | 580,000 |
| latex | 16,323 | 96.8% | 97.5% | 97.5% | 99.9% | 96.3% | 90.6% | 150,000 |
| text | 36,143 | 99.6% | 100.0% | 100.0% | 99.8% | 64.4% | 65.4% | 160,000 |

### Text output

| From | Formulas | Fully converted | Idempotent | Same as text of LaTeX output | Round trip to LaTeX | Formulas a second |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mathml | 19,820 | 99.5% | 94.7% | 74.1% | 52.6% | 650,000 |
| latex | 16,323 | 96.8% | 96.7% | 98.9% | 64.9% | 160,000 |
| text | 36,143 | 100.0% | 99.9% | 85.6% | 99.2% | 170,000 |

### MathML output

| From | Formulas | Fully converted | Idempotent | Round trip to LaTeX | Formulas a second |
| --- | ---: | ---: | ---: | ---: | ---: |
| mathml | 19,820 | 99.5% | 99.7% | 99.9% | 530,000 |
| latex | 16,323 | 96.8% | 99.4% | 99.4% | 130,000 |
| text | 36,143 | 100.0% | 98.7% | 99.8% | 130,000 |

Measured on 36,143 formulas held out for testing from the [mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus/tree/0db52f3f1183fa7e396dc5bcbe659235ae48e71c) at revision `0db52f3f1183`; the text input is the text output of each of them. *Fully converted*: nothing was left unconverted. *Accepted*: the renderer displays the LaTeX without error. *Idempotent*: the output, converted again from its own format, comes out unchanged. *Same as text of LaTeX output*: the text equals the text that the LaTeX output of the formula converts to. *Round trip to LaTeX*: the output, converted to LaTeX, gives the LaTeX output of the formula. *Looks like*: the output and the LaTeX input, or for other input the LaTeX that its source also gives, look the same in MathJax, once the reference's spellings that the output writes in one form, such as `\ldots`, are taken as that form. *Formulas a second*: typical formulas converted through the Python package's `convert_batch` on one core of a GitHub-hosted ubuntu-latest runner (AMD EPYC 7763 64-Core Processor), as measured for the README's speed.

<!-- coverage:end -->

## Documentation

The [documentation](https://mathconv.dev/docs/) covers:

- [Getting started](https://mathconv.dev/docs/guide/getting-started/): installation and a first conversion.
- [Python API reference](https://mathconv.dev/docs/guide/python-api/): the API, its errors and threads.
- [JavaScript API reference](https://mathconv.dev/docs/guide/javascript-api/): the npm package and loading its WebAssembly module.
- [Conversion options](https://mathconv.dev/docs/guide/options/): delimiters, equation labels, preambles and carried TeX.
- Supported input: [MathML](https://mathconv.dev/docs/guide/supported-mathml/), [LaTeX](https://mathconv.dev/docs/guide/supported-latex/) and [text](https://mathconv.dev/docs/guide/supported-text/), what is read and what is kept as written.
- Output style: [LaTeX](https://mathconv.dev/docs/guide/latex-style/), [MathML](https://mathconv.dev/docs/guide/mathml-output/) and [text](https://mathconv.dev/docs/guide/text-output/), what the output looks like and why.
- [Conversions](https://mathconv.dev/conversions/): a page for each conversion, with worked examples and measured coverage.
- [Contributing](https://github.com/viktor-shcherb/mathconv/blob/main/CONTRIBUTING.md): reporting problems and changing the code.

## Contributing

If a formula converts wrongly, open an issue with the
[wrong-conversion form](https://github.com/viktor-shcherb/mathconv/issues/new/choose),
giving the input and the output you got.
Report security problems privately, as the
[security policy](https://github.com/viktor-shcherb/mathconv/blob/main/SECURITY.md)
describes. Other questions can go to
[hello@mathconv.dev](mailto:hello@mathconv.dev).

## Licence

mathconv is released under the
[MIT licence](https://github.com/viktor-shcherb/mathconv/blob/main/LICENSE).
[NOTICE](https://github.com/viktor-shcherb/mathconv/blob/main/NOTICE)
covers the W3C data its symbol tables are generated from.
