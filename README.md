# mathconv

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
pages, articles or e-books need to become LaTeX.

- **One style.** A formula always gives the same LaTeX, whichever tool
  wrote its MathML, in the style a careful author types by hand.
- **Accepted by renderers.** Every LaTeX output is accepted by KaTeX and
  MathJax, the libraries that display LaTeX in web browsers, with their
  default settings.
- **Fast.** The Rust core converts the project's
  [benchmark set](https://github.com/viktor-shcherb/mathconv/blob/main/docs/07-testing.md#the-benchmark)
  at about 590,000 formulas per second on one core of an Apple M3.
- **Nothing silently lost.** Broken markup is repaired rather than
  rejected. Anything mathconv cannot convert is kept as plain text and
  listed in the result, so such formulas can be found and filtered.

## Installation

```sh
pip install --pre mathconv
```

mathconv needs Python 3.10 or later. Prebuilt packages (wheels) are
available for Linux, macOS and Windows; on other platforms pip builds
from source, which needs a Rust compiler.

mathconv is at an early version, published as pre-releases of 0.1,
which is why pip needs `--pre`. Until the first stable version, the API
and the LaTeX written for a given formula can change between releases,
as the [changelog](https://github.com/viktor-shcherb/mathconv/blob/main/CHANGELOG.md)
records. Pin the version when you need reproducible output.

## Usage

```python
import mathconv

mathml = "<math><msqrt><msup><mi>x</mi><mn>2</mn></msup><mo>+</mo><mn>1</mn></msqrt></math>"
mathconv.convert(mathml)
# '\\sqrt{x^2 + 1}'
mathconv.convert(mathml, target="text")
# 'sqrt(x^2 + 1)'
```

Each input is one formula; finding the formulas in a page or document is
up to the caller. A `Converter` keeps its options, converts a list of
formulas in one call, and returns the details of each conversion. This
one wraps each formula in dollar signs, as LaTeX and Markdown documents
do:

```python
converter = mathconv.Converter(delimiters="dollar")
converter.convert_batch(["<math><mi>a</mi></math>", '<math display="block"><mi>b</mi></math>'])
# ['$a$', '$$b$$']
result = converter.result('<math display="block"><mi>x</mi><mo>+</mo><b>y</b></math>')
result.output   # '$$x + y$$'
result.display  # True: the formula stands on its own line
[(f.code, f.detail) for f in result.fallbacks]  # [('unknown-element', 'b')]: kept as text
```

## What it supports

mathconv reads MathML in all its versions, from XML documents and from
HTML pages, in both of its forms: presentation markup, which describes
how a formula looks, and content markup, which describes what it means.
It writes LaTeX or plain text. When the MathML carries the LaTeX it was
generated from, mathconv can return that LaTeX instead. It does not
read LaTeX, draw formulas, or find formulas in a page.

## Quality

The table below is generated from the
[mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus),
a public collection of about 235,000 MathML formulas from openly
licensed journal articles, arXiv papers, Wikipedia, textbooks and the
output of common LaTeX-to-MathML converters.
[Testing](https://github.com/viktor-shcherb/mathconv/blob/main/docs/07-testing.md#corpus-evaluation)
describes the method.

<!-- coverage:start -->

| From | To | Formulas | Fully converted | Accepted by KaTeX | Accepted by MathJax | Looks like author's LaTeX | Looks like normalised LaTeX |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mathml | latex | 20,000 | 99.5% | 100.0% | 100.0% | 80.4% | 68.6% |
| mathml | text | 20,000 | 99.8% | - | - | - | - |

The table measures 20,000 formulas from the part of the [mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus/tree/f84cf205ba12d02f5dc8558dcdf70896e026f66a) held out for testing, at revision `f84cf205ba12`, with each source and producing tool represented in proportion. *Fully converted* means that mathconv reported nothing it could not convert. The KaTeX and MathJax columns give the share of LaTeX outputs that each renderer displays without error, with its default settings. The last two columns count only formulas whose source also gives LaTeX, either as the author wrote it or as normalised (rewritten) by a conversion tool: they give the share for which MathJax draws the output and that LaTeX with the same symbols in the same places, within a small tolerance. A dash marks a measure that does not apply.

<!-- coverage:end -->

## Documentation

The documents build on each other in this order.

1. [Concepts](https://github.com/viktor-shcherb/mathconv/blob/main/docs/01-concepts.md):
   MathML and LaTeX in brief, and the terms used throughout.
2. [Usage](https://github.com/viktor-shcherb/mathconv/blob/main/docs/02-usage.md):
   the Python and Rust APIs, options, results and errors.
3. [Architecture](https://github.com/viktor-shcherb/mathconv/blob/main/docs/03-architecture.md):
   how a conversion works inside.
4. [LaTeX output style](https://github.com/viktor-shcherb/mathconv/blob/main/docs/04-latex-style.md):
   the LaTeX written for each kind of formula.
5. [Text output](https://github.com/viktor-shcherb/mathconv/blob/main/docs/05-text-output.md):
   the plain-text form of each kind of formula.
6. [Project layout](https://github.com/viktor-shcherb/mathconv/blob/main/docs/06-project-layout.md):
   where the code lives, licensing and packaging.
7. [Testing](https://github.com/viktor-shcherb/mathconv/blob/main/docs/07-testing.md):
   test cases, corpus evaluation, fuzzing and benchmarks.

## Contributing

If a formula converts wrongly, open an issue with the
[wrong-conversion form](https://github.com/viktor-shcherb/mathconv/issues/new/choose);
the MathML input and the output you got are enough to start.
[Contributing](https://github.com/viktor-shcherb/mathconv/blob/main/CONTRIBUTING.md)
covers bug reports, development setup and pull requests.

## Licence

mathconv is released under the
[MIT licence](https://github.com/viktor-shcherb/mathconv/blob/main/LICENSE).
[NOTICE](https://github.com/viktor-shcherb/mathconv/blob/main/NOTICE)
covers the W3C data its symbol tables are generated from.
