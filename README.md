<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/viktor-shcherb/mathconv/main/site/logo/lockup-dark.svg">
    <img alt="mathconv" src="https://raw.githubusercontent.com/viktor-shcherb/mathconv/main/site/logo/lockup-light.svg" width="186" height="48">
  </picture>
</h1>

mathconv converts math formulas from MathML, the markup that web pages,
e-books and journal articles use for mathematics, into LaTeX, the
notation most people use to type mathematics, or into plain text. It is
a Python package with its core written in Rust.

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

- **One style:** a formula gives the same LaTeX whichever tool wrote its MathML.
- **Renders:** KaTeX and MathJax, the common web renderers, accept every output.
- **Fast:** <!-- speed:start -->about 800,000 typical formulas a second through `convert_batch`, 840,000 in the Rust core, on one core of a GitHub-hosted runner ([measured](https://github.com/viktor-shcherb/mathconv/blob/main/docs/internals/03-testing.md#throughput) on 2026-12-04)<!-- speed:end -->.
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

## Quality

The [mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus)
holds about 235,000 public MathML formulas from openly licensed
articles, Wikipedia, textbooks and common converters
([how this is measured](https://github.com/viktor-shcherb/mathconv/blob/main/docs/internals/03-testing.md#corpus-evaluation)).

<!-- coverage:start -->

| From | To | Formulas | Fully converted | Accepted by KaTeX | Accepted by MathJax | Looks like author's LaTeX | Looks like normalised LaTeX |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mathml | latex | 20,000 | 99.7% | 100.0% | 100.0% | 81.3% | 68.6% |
| mathml | text | 20,000 | 99.8% | - | - | - | - |

Measured on 20,000 formulas held out for testing from the [mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus/tree/f84cf205ba12d02f5dc8558dcdf70896e026f66a) at revision `f84cf205ba12`. *Fully converted*: nothing was left unconverted. *Accepted*: the renderer displays the LaTeX without error. *Looks like*: where the source also gives LaTeX, both look the same in MathJax.

<!-- coverage:end -->

## Documentation

- [Usage](https://github.com/viktor-shcherb/mathconv/blob/main/docs/guide/02-python-api.md): the API and its options.
- [LaTeX output style](https://github.com/viktor-shcherb/mathconv/blob/main/docs/guide/09-latex-style.md): what the output looks like and why.
- [Testing](https://github.com/viktor-shcherb/mathconv/blob/main/docs/internals/03-testing.md): how quality is measured.
- [Contributing](https://github.com/viktor-shcherb/mathconv/blob/main/CONTRIBUTING.md): reporting problems and changing the code.

The other documents are in [docs](https://github.com/viktor-shcherb/mathconv/tree/main/docs).

## Contributing

If a formula converts wrongly, open an issue with the
[wrong-conversion form](https://github.com/viktor-shcherb/mathconv/issues/new/choose),
giving the MathML and the output you got.
Report security problems privately, as the
[security policy](https://github.com/viktor-shcherb/mathconv/blob/main/SECURITY.md)
describes. Other questions can go to
[hello@mathconv.dev](mailto:hello@mathconv.dev).

## Licence

mathconv is released under the
[MIT licence](https://github.com/viktor-shcherb/mathconv/blob/main/LICENSE).
[NOTICE](https://github.com/viktor-shcherb/mathconv/blob/main/NOTICE)
covers the W3C data its symbol tables are generated from.
