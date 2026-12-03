# mathconv

mathconv converts mathematical formulas between formats. Readers
translate each input format into a shared intermediate representation,
and writers generate each output format from it. mathconv reads MathML,
the markup used for mathematics in web pages, e-books and scientific
articles, both its presentation markup and its content markup, and
writes LaTeX or readable plain Unicode text.

The LaTeX output follows one consistent style, close to what a careful
author writes by hand, and the same formula always produces the same
LaTeX regardless of how its MathML was written. This makes mathconv a
good fit for preparing language model training data, where formulas
from many sources should look alike, and for any other task that needs
formulas in a canonical form. Every converted formula renders in KaTeX
and MathJax, the two common LaTeX renderers for the web, with their
default settings.

The engine is written in Rust and designed for converting large
collections of formulas. It is distributed as a Python package with
prebuilt wheels:

```sh
pip install mathconv
```

Pre-releases, such as `0.1.0a1`, install only with
`pip install --pre mathconv`. The [changelog](CHANGELOG.md) lists the
changes in each version.

mathconv supports Python 3.10 and later. Wheels are available for
Linux, macOS and Windows (see
[Usage](docs/02-usage.md#python-versions-and-platforms) for the full
list); on other platforms pip builds from source, which requires a Rust
compiler.

## Usage

### Converting a formula

```python
import mathconv

mathconv.convert("<math><msup><mi>x</mi><mn>2</mn></msup></math>")
# 'x^2'
```

Each input is a single formula. Extracting formulas from a web page or
running text is up to the caller.

### Formats

The source and target formats default to MathML and LaTeX. Pass
`target` to choose another output format:

```python
mathconv.convert("<math><mfrac><mi>a</mi><mi>b</mi></mfrac></math>", target="text")
# 'a/b'
```

### Full results

A `Converter` stores the formats and options, and `result` returns the
output together with its metadata:

```python
converter = mathconv.Converter(source="mathml", target="latex")
result = converter.result('<math display="block"><mfrac><mi>a</mi><mi>b</mi></mfrac></math>')
result.output      # '\\frac{a}{b}'
result.display     # True: the formula is set on its own line
result.taken_from  # 'markup': converted from the MathML markup
result.fallbacks   # []: every element was converted
```

### Batch conversion

Batch methods convert a list of formulas, preserving their order, and
release the GIL while they run. With `delimiters="paren"`, each formula
is wrapped in LaTeX inline or display math delimiters:

```python
converter = mathconv.Converter(delimiters="paren")
converter.convert_batch(["<math><mi>a</mi></math>", '<math display="block"><mi>b</mi></math>'])
# ['\\(a\\)', '\\[b\\]']
```

## Documentation

The documents are meant to be read in order; each one uses only terms
introduced earlier.

1. [Concepts](docs/01-concepts.md): terms and background used
   throughout the documentation.
2. [Usage](docs/02-usage.md): the Python and Rust APIs, options,
   results and fallback codes.
3. [Architecture](docs/03-architecture.md): the conversion pipeline
   and the math tree.
4. [LaTeX output style](docs/04-latex-style.md): the rules that
   determine the LaTeX for each construct.
5. [Text output](docs/05-text-output.md): the rules for writing
   formulas as plain Unicode text.
6. [Project layout](docs/06-project-layout.md): code organisation,
   generated tables, licensing and packaging.
7. [Testing](docs/07-testing.md): test cases, invariants, corpus
   evaluation, fuzzing and benchmarks.
8. [Contributing](CONTRIBUTING.md): bug reports, development setup,
   design principles and pull requests.

## Corpus and coverage

The [mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus)
is a Hugging Face dataset of individual MathML formulas from openly
licensed documents, with the source, producer and licence of each row;
part of the rows carry reference TeX. It has a development split and a
test split. `cargo xtask eval` converts an evaluation sample of the
test split at a pinned revision and generates the table below.

<!-- coverage:start -->

| Source | Target | Formulas evaluated | Converted without fallback | Accepted by KaTeX | Accepted by MathJax | Looks like author TeX | Looks like normalised TeX |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mathml | latex | 20000 | 99.5% | 100.0% | 100.0% | 79.9% | 54.1% |
| mathml | text | 20000 | 99.8% | - | - | - | - |

The formulas are the evaluation sample of the [mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus/tree/f84cf205ba12d02f5dc8558dcdf70896e026f66a) at revision `f84cf205ba12`: 20000 formulas drawn from its test split, stratified by source and producer. A formula is converted without fallback when the engine converts all of it and reports no fallback code, so no element is kept only as text or left out. The renderer columns give the share of LaTeX outputs that KaTeX and MathJax accept with their default settings. The reference columns give the share of formulas with reference TeX whose output looks like the reference: MathJax draws both with the same glyphs and rules, and none lies more than 0.1 em from its counterpart. A dash means the sample has none.

<!-- coverage:end -->

## Licence

mathconv is licensed under the [MIT licence](LICENSE). `NOTICE`
covers the W3C data from which its symbol tables are generated.
