# mathconv

mathconv converts mathematical formulas between formats. Every reader
turns a formula into one shared representation, and every writer
produces a format from it. mathconv reads MathML, the markup that web
pages, e-books and scientific articles use for mathematics, and writes
LaTeX, the notation most people type mathematics in, or readable plain
Unicode text.

Every converted formula comes out in one consistent LaTeX style, close
to what a careful person writes by hand. The same formula gives the
same LaTeX, however its MathML was written. This makes mathconv suited
to preparing text for training language models, where formulas from
many sources should look alike, and to any other task that needs
formulas in a common format. KaTeX and MathJax, the two common LaTeX
renderers for the web, accept every converted formula.

The engine is written in Rust and built for converting large
collections of formulas. It is used from Python and installs with pip
as a prebuilt package:

```sh
pip install mathconv
```

Releases that are not final yet, such as `0.1.0a1`, install only with
`pip install --pre mathconv`. The [changelog](CHANGELOG.md) lists what
each version changes.

mathconv supports Python 3.10 and later. Prebuilt packages exist for
Linux, macOS and Windows; the platforms are listed in
[Using mathconv](docs/02-using-mathconv.md#python-versions-and-platforms).
On other platforms pip builds mathconv from source, which needs a Rust
compiler.

## Usage

### Convert one formula

```python
import mathconv

mathconv.convert("<math><msup><mi>x</mi><mn>2</mn></msup></math>")
# 'x^2'
```

Each input is one formula. Finding formulas in a web page or in
running text is done before calling mathconv.

### Choose formats

The source and target formats default to MathML and LaTeX. Name them
to choose others:

```python
mathconv.convert("<math><mfrac><mi>a</mi><mi>b</mi></mfrac></math>", target="text")
# 'a/b'
```

### Get more than a string

A converter holds the formats and options and gives the full result:

```python
converter = mathconv.Converter(source="mathml", target="latex")
result = converter.result('<math display="block"><mfrac><mi>a</mi><mi>b</mi></mfrac></math>')
result.output      # '\\frac{a}{b}'
result.display     # True: the formula is set on its own line
result.taken_from  # 'markup': converted from the MathML markup
result.fallbacks   # []: every element was converted
```

### Convert many

A batch call converts a list of formulas and keeps their order. Other
Python threads run while it works. With `delimiters="paren"` each
formula is wrapped in the LaTeX markers for inline or display
mathematics:

```python
converter = mathconv.Converter(delimiters="paren")
converter.convert_batch(["<math><mi>a</mi></math>", '<math display="block"><mi>b</mi></math>'])
# ['\\(a\\)', '\\[b\\]']
```

## Documentation

Read the documents in this order. Each document uses only terms
defined in it or in the documents before it.

1. [Concepts](docs/01-concepts.md): the words used everywhere else.
2. [Using mathconv](docs/02-using-mathconv.md): the Python and Rust
   interfaces, options, the result and its fallback codes.
3. [How conversion works](docs/03-how-conversion-works.md): readers,
   writers, the stages of a conversion and the math tree.
4. [LaTeX style](docs/04-latex-style.md): the rules that decide the
   exact LaTeX for each kind of formula.
5. [Text style](docs/05-text-style.md): the rules for plain text
   output.
6. [Project layout](docs/06-project-layout.md): where new code goes,
   where each part lives, generated tables, licences and packaging.
7. [Testing](docs/07-testing.md): test cases, the checks run on every
   conversion, corpus evaluation, fuzzing and the benchmark.
8. [Contributing](CONTRIBUTING.md): reporting problems, setting up,
   the values behind the code, and pull requests.

## Corpus and coverage

The [mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus)
is a Hugging Face dataset of MathML formulas from open-access articles,
each row with its source and licence. `cargo xtask eval` converts the
corpus at a fixed revision and writes the table below.

<!-- coverage:start -->

| Source | Target | Formulas evaluated | Converted without fallback |
| --- | --- | ---: | ---: |
| mathml | latex | 6170 | 98.6% |
| mathml | text | 6170 | 98.6% |

Formulas are from the [mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus/tree/056e950092ba3379ef8a938e7abe668b61a7d356) at revision `056e950092ba`. A formula is converted without fallback when the engine converts all of it and reports no fallback code, so no element is kept only as text or left out.

<!-- coverage:end -->

## Licence

mathconv is published under the [MIT licence](LICENSE). The notice for
the W3C data its symbol tables derive from is in `NOTICE`.
