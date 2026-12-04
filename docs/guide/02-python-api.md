# Usage

Reference for the Python and Rust APIs.

## Formats and options

Each conversion has a source format and a target format. The source
format is `mathml`, and the target formats are `latex` and `text`. The
defaults are `mathml` and `latex`.

Each option belongs to a format and is passed as a keyword argument:

| Option               | Belongs to                     | Values                           | Default  |
|----------------------|--------------------------------|----------------------------------|----------|
| `prefer_carried_tex` | `mathml`, with target `latex`  | `True`, `False`                  | `False`  |
| `drop_labels`        | `mathml`                       | `True`, `False`                  | `False`  |
| `delimiters`         | `latex`                        | `"none"`, `"dollar"`, `"paren"`  | `"none"` |

- `prefer_carried_tex=True` returns the formula's carried TeX, when
  it has suitable carried TeX, instead of converting the markup. See
  [Architecture](../internals/01-architecture.md#carried-tex) for which carried TeX
  is suitable.
- `drop_labels=True` leaves out the labels of table rows, such as
  equation numbers, for callers that number equations themselves. By
  default a label is written at the end of its line: as `\tag*{…}` in a
  display formula that the table makes up, as in `E = mc^2 \tag*{(1)}`,
  and otherwise after the line, as
  [LaTeX output style](09-latex-style.md#m4-a-row-label-is-a-tag-or-text-at-the-end-of-its-line)
  and [Text output](10-text-output.md#m1-tables-are-written-in-rows)
  describe.
- `delimiters` selects the math delimiters around the body. `"none"`
  writes the body alone, `"dollar"` writes `$…$` for an inline formula
  and `$$…$$` for a display formula, and `"paren"` writes `\(…\)` and
  `\[…\]`. A display formula with tags is accepted inside either kind
  of display delimiters, `$$\begin{align*}…\end{align*}$$` included.

## Python

### Functions

```python
mathconv.convert(text, source="mathml", target="latex", **options) -> str
```

converts a single formula to a string. Everything else goes through a
`Converter`:

```python
converter = mathconv.Converter(source="mathml", target="latex", **options)
converter.convert(text) -> str
converter.result(text) -> mathconv.Result
converter.convert_batch(texts) -> list[str]
converter.result_batch(texts) -> list[mathconv.Result]
```

Converters are immutable and can be shared between threads.

### Input

The input is a `str` holding one formula. To convert `bytes`, decode
them first, as in `data.decode("utf-8")`.

mathconv converts the first `math` element of the input and ignores
everything before and after it. Further `math` elements after the first
are ignored too, and the fallback `extra-math` records how many. Input
with no `math` element gives empty output and the fallback `no-math`.

The `mathml` source reads presentation markup and content markup alike,
in the same formula. Content markup is written in the notation of
hand-written mathematics, as [LaTeX output style](09-latex-style.md#content-markup)
describes. A `semantics` element that holds both is converted from its
presentation markup: its first child that is not an annotation when that
is presentation markup, or else its first `annotation-xml` with
presentation markup. Content
markup is converted only when no presentation markup is there.
`prefer_carried_tex` keeps its precedence over both.

Broken markup is not an error. mathconv repairs what it can, converts
what it understands, and records a fallback for the rest.

### The result

`mathconv.Result` has these attributes:

| Attribute    | Type                   | Value |
|--------------|------------------------|-------|
| `output`     | `str`                  | the formula in the target format |
| `display`    | `bool`                 | the display flag |
| `taken_from` | `str`                  | `"markup"` for converted markup; `"annotation"` or `"alttext"` for carried TeX |
| `fallbacks`  | `list[mathconv.Fallback]` | every fallback, in input order; empty for carried TeX |

`mathconv.Fallback` has the attributes `code` and `detail`, both `str`.
The detail names the element, entity, character or notation concerned,
such as `mstack` or `&foo;`. The codes are:

| Code                   | Meaning                                                  | The output contains |
|------------------------|----------------------------------------------------------|---------------------|
| `no-math`              | the input has no `math` element                          | nothing             |
| `extra-math`           | further `math` elements after the first; the detail is their number | nothing |
| `unknown-element`      | an element that is not presentation MathML, or one the reader does not convert | its text |
| `content-markup`       | content markup that the reader does not convert, such as `declare` or a qualifier outside an `apply` | its text |
| `elementary-math`      | `mstack`, `mlongdiv` or one of their parts               | its text            |
| `glyph`                | an `mglyph`                                              | its `alt` text      |
| `child-count`          | a layout element with too few or too many children, or an operator of content markup with too few or too many arguments | empty groups for missing children; extra children after the element |
| `error-element`        | an `merror`                                              | its converted content |
| `unknown-entity`       | an entity name that HTML does not define                 | the entity as literal text |
| `unmapped-character`   | a character with no LaTeX command                        | the character in text mode |
| `unsupported-notation` | an `menclose` notation the target format cannot draw     | the content without that notation |
| `depth-limit`          | elements nested deeper than 256 levels                   | the text of the deeper part |
| `size-limit`           | an input longer than 256 MiB                             | nothing             |

### Renderers

Every LaTeX output is accepted by KaTeX and MathJax in their default
settings, rendered in the mode that `display` gives: display mode for
a display formula, inline mode otherwise. The `delimiters` option marks
the mode with the delimiters it writes. A display formula can hold
`\tag*` and `align*`, which KaTeX accepts only in display mode.
KaTeX in its strict mode `error` accepts it too, with one
exception: a character with no LaTeX command is written in `\text{}`
with the fallback `unmapped-character`, and strict mode may reject such
a character as unknown (`unknownSymbol`), as in `\text{€}`. Carried TeX
is returned as its author wrote it and carries no guarantee.

### Batches

`convert_batch` and `result_batch` take any iterable of `str`, such as
a list, and return a list with one entry per input, in input order.
Formulas are converted independently, so broken markup in one formula
affects only that formula's result.

### Errors

Creating a converter with an unknown format, option or option value,
or with an option that does not belong to its formats, raises
`ValueError`; an option value of the wrong type, such as
`drop_labels=1`, raises `TypeError`. Passing an input
that is not a `str`, even as a single item of a batch, raises
`TypeError`, and the call returns no results. Nothing else raises.

### Threads

CPython runs Python code under the **GIL** (global interpreter lock),
so only one thread executes Python code at a time. Native extensions
can release the GIL while they run.

Single-formula calls hold the GIL, because one conversion takes less
time than releasing and reacquiring it. A batch call collects its
inputs, releases the GIL, converts the formulas sequentially on the
calling thread, and reacquires the GIL to build the results, so other
Python threads can run in the meantime. It reads each `str` in place
rather than copying it. To use several cores, call the batch methods
from several threads or processes.

### Python versions and platforms

mathconv supports Python 3.10 and later. Wheels are available for
Linux on x86_64 and aarch64 (with glibc or musl), macOS on x86_64 and
arm64, and Windows on x86_64. On other platforms pip builds mathconv
from source, which needs a Rust compiler.

## Rust

The engine is the `mathconv` crate. A `Converter` is created from a
`Source` and a `Target`, enums whose variants carry each format's
options. Its `convert` method takes the input `&str` and a `Workspace`
and returns the result.

A **workspace** owns the buffers a conversion uses, so reusing one
workspace across conversions avoids repeated allocation. The result
borrows its output from the workspace and is valid until the next
conversion with that workspace.

The engine spawns no threads and has no mutable global state.
Conversions can run on any thread, each with its own workspace.
