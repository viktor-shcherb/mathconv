# Using mathconv

This document is the reference for calling mathconv from Python and
from Rust.

## Formats and options

A conversion names its source format and its target format. The source
format is `mathml`; the target formats are `latex` and `text`. They
default to `mathml` and `latex`.

Options belong to a format and are passed as keyword arguments:

| Option               | Belongs to                     | Values                           | Default  |
|----------------------|--------------------------------|----------------------------------|----------|
| `prefer_carried_tex` | `mathml`, with target `latex`  | `True`, `False`                  | `False`  |
| `delimiters`         | `latex`                        | `"none"`, `"dollar"`, `"paren"`  | `"none"` |

- `prefer_carried_tex=True` returns the formula's carried TeX, when
  it has suitable carried TeX, instead of converting the markup.
  [How conversion works](03-how-conversion-works.md#carried-tex) says
  which carried TeX is suitable.
- `delimiters` chooses the markers around the body. `"none"` writes
  the body alone; `"dollar"` writes `$…$` for an inline formula and
  `$$…$$` for a display formula; `"paren"` writes `\(…\)` and
  `\[…\]`.

## Python

### Functions

```python
mathconv.convert(text, source="mathml", target="latex", **options) -> str
```

converts one formula to a string. Everything else goes through a
converter:

```python
converter = mathconv.Converter(source="mathml", target="latex", **options)
converter.convert(text) -> str
converter.result(text) -> mathconv.Result
converter.convert_batch(texts) -> list[str]
converter.result_batch(texts) -> list[mathconv.Result]
```

A converter cannot be changed after it is made, so threads may share
it.

### Input

The input is a `str` holding one formula. To convert `bytes`, decode
them first, as in `data.decode("utf-8")`.

mathconv converts the first `math` element of the input and ignores
everything before and after it, including any further `math` elements.
Input with no `math` element gives empty output and the fallback
`no-math`.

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
| `unknown-element`      | an element that is not presentation MathML, or one the reader does not convert | its text |
| `content-markup`       | content markup with no presentation markup beside it     | its text            |
| `elementary-math`      | `mstack`, `mlongdiv` or one of their parts               | its text            |
| `glyph`                | an `mglyph`                                              | its `alt` text      |
| `child-count`          | a layout element with too few or too many children       | empty groups for missing children; extra children after the element |
| `error-element`        | an `merror`                                              | its converted content |
| `unknown-entity`       | an entity name that HTML does not define                 | the entity as literal text |
| `unmapped-character`   | a character with no LaTeX command                        | the character in text mode |
| `unsupported-notation` | an `menclose` notation the target format cannot draw     | the content without that notation |
| `depth-limit`          | elements nested deeper than 256 levels                   | the text of the deeper part |
| `size-limit`           | an input longer than 256 MiB                             | nothing             |

### Batches

`convert_batch` and `result_batch` take any iterable of `str`, such as
a list, and return a list with one entry per input, in input order.
Each formula is converted on its own: broken markup in one formula
affects only that formula's result.

### Errors

Making a converter with an unknown format, or with an option that does
not belong to its formats, raises `ValueError`. Passing input that is
not a `str`, including one such item in a batch, raises `TypeError`,
and the call returns nothing. Nothing else raises.

### Threads

Python runs its code under the **GIL**, the global interpreter lock:
only one thread runs Python code at a time. Code written in another
language can release the GIL while it works.

A call that converts one formula keeps the GIL, because one conversion
takes less time than releasing and retaking it. A batch call copies its
inputs, releases the GIL, converts the formulas one after another on
the calling thread, and takes the GIL back to build the results. Other
Python threads run in the meantime. To use several processor cores,
call the batch methods from several threads or processes.

### Python versions and platforms

mathconv supports Python 3.10 and later. Prebuilt packages exist for
Linux on x86_64 and aarch64 (with glibc or musl), macOS on x86_64 and
arm64, and Windows on x86_64. On other platforms pip builds mathconv
from source, which needs a Rust compiler.

## Rust

The engine is a Rust library, a **crate**, named `mathconv`. A
`Converter` is made from a source format and a target format, each a
variant of an enumeration that carries that format's options. Its
`convert` method takes the input `&str` and a `Workspace` and returns
the result.

A **workspace** holds the memory a conversion uses. Reusing one
workspace for many conversions avoids allocating memory again. The
result borrows its output from the workspace, so it lives until the
next conversion with that workspace.

The engine starts no threads and has no global state that changes.
Conversions may run on any threads, each thread with its own
workspace.
