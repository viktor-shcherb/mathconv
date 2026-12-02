# mathconv

mathconv converts mathematical formulas from one format to another.
The conversion it provides reads MathML, the markup that web pages,
e-books and scientific articles use for mathematics, and writes LaTeX,
the notation most people type mathematics in, or readable plain
Unicode text.

Every converted formula comes out in one consistent LaTeX style, close
to what a careful person writes by hand. The same formula gives the
same LaTeX, however its MathML was written. This makes mathconv suited
to preparing text for training language models, where formulas from
many sources should look alike. It works for any other
task that needs LaTeX from MathML.

mathconv is fast. Its engine is written in Rust and converts each
formula in a single pass over a compact in-memory structure. It is used
from Python and installs with pip as a prebuilt package:

```sh
pip install mathconv
```

## Usage

Convert one formula from MathML to LaTeX:

```python
import mathconv

mathconv.convert("<math><msup><mi>x</mi><mn>2</mn></msup></math>")
# 'x^2'
```

The source and target formats default to MathML and LaTeX. Name them
to choose others:

```python
mathconv.convert("<math><mfrac><mi>a</mi><mi>b</mi></mfrac></math>", target="text")
# 'a/b'
```

Create a converter when you need more than the string. It holds the
formats and options and gives the full result:

```python
converter = mathconv.Converter(source="mathml", target="latex")
result = converter.result('<math display="block"><mfrac><mi>a</mi><mi>b</mi></mfrac></math>')
result.output     # '\\frac{a}{b}'
result.display    # True: the formula is set on its own line
result.taken_from # 'markup': converted from the MathML markup
result.fallbacks  # []: every element was converted
```

Convert many formulas in one call. The call runs on the calling thread
and lets other Python threads run meanwhile. With
`delimiters="paren"` each formula is wrapped in the LaTeX markers for
inline or display mathematics:

```python
converter = mathconv.Converter(delimiters="paren")
converter.convert_batch(["<math><mi>a</mi></math>", '<math display="block"><mi>b</mi></math>'])
# ['\\(a\\)', '\\[b\\]']
```

LaTeX converted by mathconv is always accepted by the KaTeX and
MathJax renderers.

Each input is one formula. Finding formulas in a web page or in
running text is done before calling mathconv.

## Documentation

Read the documents in this order. Each one uses only terms explained in
the documents before it.

1. [Concepts](docs/01-concepts.md): the words used everywhere else,
   such as MathML, LaTeX, display formulas, carried TeX and fallback.
2. [How conversion works](docs/02-how-conversion-works.md): readers
   and writers, the four stages of a conversion, the format-neutral
   math tree, the result and its fallback codes, and why conversion is
   fast.
3. [Output style](docs/03-output-style.md): the rules that decide the
   exact LaTeX and text written for each kind of formula.
4. [Testing](docs/04-testing.md): test cases, the checks run on every
   conversion, fuzzing and the benchmark.
5. [Contributing](docs/05-contributing.md): how to take a task from
   start to landing, and the rules for code and commits.
6. [Project layout](docs/06-project-layout.md): where each part of the
   project lives and where new code goes.

## Licence

mathconv is published under the [MIT licence](LICENSE). Its symbol
tables are derived from W3C data, which carries the W3C Software Notice
in the `NOTICE` file.
