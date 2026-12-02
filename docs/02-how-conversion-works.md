# How conversion works

## Readers, writers and the math tree

mathconv is a set of readers and writers around one shared data
structure, the **math tree**.

- A **format** is a way of writing formulas. A conversion reads its
  **source format** and writes its **target format**. mathconv knows
  the source format `mathml` and the target formats `latex` and
  `text`.
- A **reader** takes one formula in its source format and produces a
  math tree.
- A **writer** takes a math tree and produces the formula in its
  target format.
- The **math tree** describes the structure of a formula, such as
  "a fraction whose numerator is x", without reference to any format.

A conversion picks one reader and one writer. Every reader works with
every writer, because they meet only in the math tree.

The input to a reader is always one formula. Finding formulas in a
web page or in running text, and recovering formulas from rendered
output such as the images and HTML that MathJax and KaTeX produce,
happen before mathconv is called.

## The four stages

A conversion runs in four stages. Each stage receives one piece of
data, produces the next, and knows nothing about the stages around it.

```
input string
    │
    │  1. parse     reader: input text to the format's own tree
    ▼
syntax tree ───────────────────────────────┐ carried TeX, when the
    │                                      │ caller prefers it
    │  2. lower     reader: format's tree  │
    ▼              to the math tree        │
math tree                                  │
    │                                      │
    │  3. rewrite   shared: ordered rules  │
    ▼              normalise the tree      │
math tree                                  │
    │                                      │
    │  4. write     writer: one fixed style │
    ▼                                      │
result: output, display flag, taken from, fallbacks ◄┘
```

Stages 1 and 2 belong to the reader. Stage 3 is shared by all
conversions. Stage 4 belongs to the writer.

### What a reader provides

A reader provides two stages:

- **Parse** turns the input string into a **syntax tree**: the
  structure of the input in the terms of its own format, such as
  MathML elements and attributes.
- **Lower** turns the syntax tree into a math tree. Lowering settles
  every default of the format, so that later stages never look at the
  source format again.

A reader also reports the **display flag**, any **fallbacks** it made,
and, when its format can carry TeX, the carried TeX it found. Its
output must be a **valid** math tree: every node has the children its
kind requires, as listed under [The math tree](#the-math-tree).

### What a writer provides

A writer turns a valid math tree into a string. It handles every kind
of node in the math tree. It writes in one fixed style, so that equal
trees give equal strings. It reports a fallback for anything it cannot
express in its format. Its output never contains raw tags.

### Adding a format

A further source format is a further reader; a further target format is
a further writer. Neither changes any existing reader, writer or
function signature: the caller names formats by their names, and the
set of names grows.

When a format needs something the math tree cannot express, the math
tree changes for everyone: an existing kind of node is reshaped or a
kind is added, and every reader and writer is updated in the same
change. The set of kinds stays closed: every writer always knows every
kind.

## The math tree

The math tree is a closed set of node kinds. A node has fields and an
ordered list of children; the meaning of each child comes from its
position.

An **empty row** (a `Row` with no children) in a position means
"nothing here": a missing superscript, a missing root index, a missing
delimiter.

| Kind        | Fields                                          | Children, by position |
|-------------|-------------------------------------------------|-----------------------|
| `Token`     | class, text, variant, operator properties       | none                  |
| `Text`      | text, variant                                   | none                  |
| `Row`       |                                                 | any number of nodes   |
| `Fraction`  | line: normal or none                            | numerator, denominator |
| `Script`    | number of right pairs, number of left pairs     | base, then each right pair (subscript, superscript), then each left pair |
| `UnderOver` | accent below, accent above, movable limits      | base, below, above    |
| `Root`      |                                                 | radicand, index       |
| `Fence`     | stretchy                                        | opening `Token`, content `Row`, closing `Token` |
| `Table`     | role, column count, column alignments, lines    | one `Row` per table row, each holding one `Row` per cell |
| `Enclosure` | set of notations                                | content               |
| `Space`     | width                                           | none                  |
| `Phantom`   | shown, kept dimensions                          | content               |
| `Verbatim`  | notation, form, head, argument brackets         | arguments, then the body of an environment |
| `Unknown`   |                                                 | any number of nodes   |

Each kind in detail:

- **`Token`** is one symbol, name or number. Its **class** is one of
  *identifier* (`x`, `sin`), *number* (`3.14`), *operator* (`+`, `(`,
  `∑`) or *function name* (an identifier that names a function, such as
  `sin` before its argument). Its **variant** is the letter style.
  An operator carries its resolved form and the properties stretchy,
  large operator, movable limits, fence and separator.
- **`Text`** is ordinary text, such as `if` or `for all`.
- **`Row`** is a sequence of nodes placed left to right. It also serves
  as each cell of a table and as "nothing" when empty.
- **`Fraction`** is a numerator over a denominator. A fraction drawn
  without a line, such as a binomial coefficient, has line *none*.
- **`Script`** is a base with scripts. Scripts come in pairs of a
  subscript and a superscript, on the right of the base or on the
  left. A missing script in a pair is an empty row. In MathML, `msub`,
  `msup` and `msubsup` give one right pair, and `mmultiscripts` gives
  any number of right and left pairs.
- **`UnderOver`** is a base with something set directly below, above,
  or both. The accent flags say whether the item below or above is an
  accent, such as a hat or a bar. Movable limits means the items move
  to script positions in inline formulas, as the limits of `∑` do.
- **`Root`** is a radicand with an index. A square root has an empty
  index.
- **`Fence`** is content between an opening and a closing delimiter.
  Each delimiter is a `Token`; a token with empty text means no
  delimiter on that side. Separators, such as the commas of a list,
  are operator tokens in the content. Stretchy fences grow with their
  content.
- **`Table`** is a grid of cells. Its **role** is *matrix* (a grid of
  entries, as in a matrix or a list of cases) or *equations* (lines of
  a multi-line formula, aligned at their relations). Rows shorter than
  the column count are padded with empty cells. Column alignments
  (left, centre, right) and lines between rows and columns are stored
  with the table.
- **`Enclosure`** is content with notations drawn around or across it:
  box, rounded box, circle, the four sides, the two diagonal strikes,
  horizontal and vertical strikes, radical, long division and the other
  MathML notations.
- **`Space`** is blank space with a width in eighteenths of an em. An
  em is a length equal to the font size; LaTeX defines its spacing
  commands in eighteenths of an em. Negative widths are allowed.
- **`Phantom`** is content whose drawing and whose space are set
  separately. **Shown** says whether the content is drawn. **Kept
  dimensions** say which of its width, height and depth take up space.
  Hidden content with all dimensions kept is an invisible placeholder;
  shown content with no height or depth is content that does not push
  lines apart.
- **`Verbatim`** is a piece of a source notation that a reader keeps
  without interpreting it. Its **notation** names the format it is
  written in, such as `latex`. Its **form** is *command* or
  *environment*. Its **head** is the source text of the command name or
  environment name. Its children are the arguments, each converted
  normally, and, for an environment, the body. The **argument
  brackets** record for each argument whether it was in braces or
  square brackets. A writer for the same notation writes the head and
  the brackets unchanged around its own rendering of the arguments.
- **`Unknown`** is content that could not be converted. Its children
  are whatever could be lowered from inside it, and its loose text as
  one token per character. Writers write it like a row; it exists so
  that the fallback is recorded and visible in the tree.

### Layout in memory

The math tree is stored as one array of fixed-size nodes in
**pre-order**: each node comes directly before its children, and its
children come before its next sibling. Each node records the index
just past its last descendant. So the first child of node `i` is node
`i + 1`, and the next sibling of a child `c` is the node at the index
recorded in `c`. Walking the tree needs no pointers and no separate
allocations.

Each node is a record of 16 bytes: the kind with its small fields, a
reference to its text, and the end index. Text that appears in the
input is not copied. A text reference is an offset and a length,
either into the input string or, for text that differs from the input (decoded
entities, flattened text, added quotes), into one **scratch buffer**.
Data too large for a node record, such as the column alignments of a
table, sits in a side array; the node holds its index.

All arrays and buffers belong to a **workspace**, which the caller
passes to each conversion. A conversion clears the workspace and
reuses its memory. Converting many formulas with one workspace
allocates memory only while the workspace grows to fit the largest
formula; after that, the only allocation is the output string.

## The MathML reader

### Parse

The MathML parser receives the input string and produces the **MathML
tree**, the syntax tree of the MathML reader: the elements of the first
`math` element, with their names, attributes and text, in document
order.

The parser is hand-written and works directly on the bytes of the
input. It finds the next `<` or `&` with a fast byte search and treats
everything in between as text.

It accepts XML MathML and HTML5 MathML, and repairs the mistakes found
in real pages by these rules:

- **Names.** A prefix such as `mml:` is removed from element names.
  Names are compared without regard to letter case. Namespace
  declarations are read as ordinary attributes and otherwise ignored.
- **Attributes.** Values may be in double quotes, single quotes or no
  quotes. An attribute without a value has the empty value.
- **Entities.** Every HTML entity name and every character reference
  is replaced by its character. An entity name that HTML does not
  define is kept as literal text, such as `&foo;`, and reported as a
  fallback.
- **Closing tags.** A closing tag closes the nearest open element with
  that name, and every element opened inside it. A closing tag with no
  matching open element is ignored. At the end of the input every open
  element is closed.
- **Token elements.** A token element such as `mi` holds only text. The
  opening tag of any MathML element closes an open token element.
  Other markup inside a token element, such as an HTML `<b>`, adds its
  text to the token.
- **Everything else.** Comments, processing instructions, the XML
  declaration and document type declarations are skipped. The text of
  a `CDATA` section is kept as text. Anything before the first `math`
  element or after its end is ignored.

When the input contains no `math` element, the conversion ends here.
The result has empty output and the fallback code `no-math`.

The MathML tree is stored like the math tree: a flat array in
pre-order, with elements in place of nodes, referring to text by
position.

The display flag is true when the `math` element has `display="block"`
or `mode="display"`.

### Annotations and carried TeX

A `semantics` element holds one formula as its first child, followed
by annotations: `annotation` elements with text and `annotation-xml`
elements with markup. Each annotation names its notation in its
`encoding` attribute. The reader uses them as follows.

**The formula to convert.** When the first child of `semantics` is
presentation markup, it is the formula. When it is content markup, the
first `annotation-xml` whose encoding is `MathML-Presentation` or
`application/mathml-presentation+xml` is the formula. When neither
exists, the first child is the formula, and its content markup becomes
a fallback.

**Carried TeX.** An `annotation` holds carried TeX when its encoding is
one of these, compared without regard to case and surrounding spaces:

- `application/x-tex`
- `application/x-latex`
- `application/tex`
- `text/x-tex`
- `text/x-latex`
- `text/tex`
- `TeX`
- `LaTeX`

It counts only when its `semantics` element covers the whole formula:
the `semantics` is the only child of `math`, or the only child of an
`mrow` that is the only child of `math`. The `alttext` attribute of the
`math` element is the other place for carried TeX.

**Other annotations.** Annotations in any other encoding, such as
MathType, WIRIS or StarMath (`application/x-starmath`) data, or an
encoding the reader does not recognise, are never part of the output.
The presentation markup is converted instead.

**Preferring carried TeX.** The option `prefer_carried_tex` decides
whether carried TeX replaces conversion. It is off by default, because
carried TeX keeps the style of whoever wrote it and is therefore not
canonical. It applies only when the target format is `latex`.

When the option is on, mathconv takes the first usable source in this
order: the TeX annotation, then `alttext`, then conversion of the
markup. Carried TeX is prepared by removing surrounding whitespace and
one pair of surrounding delimiters (`$…$`, `$$…$$`, `\(…\)` or
`\[…\]`). It is usable when the prepared text is not empty and contains
no sequence that looks like a raw tag: `<` followed by a letter, `/`,
`!` or `?`. Usable carried TeX is returned as its author wrote it,
after that preparation. The style rules and the check that KaTeX and
MathJax accept the output apply to converted markup only.

### Lower

Each MathML element maps to one node of the math tree, or disappears
into its parent, by a fixed table.

| MathML                         | Math tree                                       |
|--------------------------------|-------------------------------------------------|
| `mi`, `mn`, `mo`               | `Token`                                         |
| `mtext`, `ms`                  | `Text` (an `ms` gets its quotes added)          |
| `mspace`                       | `Space`                                         |
| `mrow`, `math`, `mstyle`, `mpadded`, `merror` | `Row`                            |
| `mfrac`                        | `Fraction`                                      |
| `msqrt`, `mroot`               | `Root`                                          |
| `msub`, `msup`, `msubsup`, `mmultiscripts` | `Script`                            |
| `munder`, `mover`, `munderover` | `UnderOver`                                    |
| `mfenced`                      | `Fence` around a `Row` with separator tokens    |
| `menclose`                     | `Enclosure`                                     |
| `mtable`, `mtr`, `mtd`         | `Table` of `Row` cells                          |
| `mlabeledtr`                   | like `mtr`; its label cell is dropped           |
| `mphantom`                     | `Phantom`, hidden, keeping all dimensions       |
| `maction`                      | the child it shows (chosen by `selection`, else the first) |
| `semantics`                    | the formula chosen as described above           |
| `mglyph`                       | `Unknown` holding the `alt` text; code `glyph`  |
| content markup                 | `Unknown`; code `content-markup`                |
| elementary math                | `Unknown`; code `elementary-math`               |
| any other element              | `Unknown`; code `unknown-element`               |

An `Unknown` node holds the children of its element, lowered by the
same table. Text directly inside the element becomes one token per
character: digits are numbers, letters are identifiers, and every other
character is an operator; whitespace is dropped. Only the outermost
`Unknown` of a nested group records a fallback.

Lowering also settles everything that MathML leaves to defaults:

- **Variants.** Each token gets an explicit variant. A one-letter
  identifier without `mathvariant` is italic; a longer one is normal
  (upright). A `mathvariant` on `mstyle` applies to the tokens inside.
  Styled Unicode letters become the plain letter with the matching
  variant: 𝐱 becomes `x` in bold.
- **Operator form and properties.** Each operator token gets its form
  from its position or its `form` attribute, and its properties from
  the operator dictionary, adjusted by the `stretchy`, `largeop`,
  `movablelimits`, `fence` and `separator` attributes.
- **Child counts.** A layout element with too few children gets empty
  rows in the missing positions. Extra children are placed in a row
  after the node. Both are reported with the code `child-count`.
- **Combining marks.** A token ending in a combining accent, such as
  `x` followed by U+0302, becomes an `UnderOver` node with the accent
  above the token.
- **Tables.** A table whose column alignments alternate right and
  left, or which has `displaystyle="true"`, is a table of equations.
  Any other table is a matrix.
- **Dropped settings.** Colours, sizes, explicit operator spacing,
  `mpadded` dimensions and `scriptlevel` are dropped, and so is
  `displaystyle` once tables are classified.
  Line breaks in `mspace` and `mo` are dropped. Table row labels are
  dropped.
- **Errors.** An `merror` keeps its content and is reported with the
  code `error-element`.
- **Depth.** Elements nested deeper than 256 levels are replaced by
  one `Unknown` node holding their flattened text as one token per
  character, with the code `depth-limit`. This bound keeps every later stage within a known
  amount of stack.

## Rewrite

**Rewriting** normalises the math tree so that writers see one shape
for each kind of formula, whichever reader produced it. It is an
ordered list of **rules**. Each rule is one function that reads the
whole tree and writes a changed copy into a second array of the
workspace; the two arrays then swap roles for the next rule.

A rule:

- is stated in terms of the math tree only;
- does one job and is independent of every other rule, except that it
  may rely on the rules before it in the list;
- gives the same tree when applied to its own output;
- produces a valid tree;
- records every token character it removes, so that tests can account
  for all input characters.

Examples of rules:

- **Flatten rows.** A row inside a row is replaced by its children. A
  row with one child, in a place where any node may stand, is replaced
  by that child.
- **Drop invisible operators.** Tokens holding only invisible
  operators are removed.
- **Recognise function names.** An identifier that spells a known
  function name, such as `sin` or `log`, becomes a function name. So
  does a run of one-letter identifiers spelling such a name when
  function application follows it in the input.
- **Pair fences.** In a row, a fence operator that opens and a later
  one that closes become a `Fence` node around the nodes between
  them. Vertical bars, which open and close with the same character,
  pair by position: a bar after an operator or at the start of a row
  opens, any other bar closes.

The ordered list of rules is in one place in the code and is the only
place that states the order.

## The writers

### The LaTeX writer

The LaTeX writer walks the math tree once and appends LaTeX to the
output string. It applies one fixed style, described in
[Output style](03-output-style.md). It looks up the LaTeX command for
each character in the **symbol table**.

### The text writer

The text writer writes a formula as readable plain Unicode text on one
line, such as `x^2 + 1` or `sqrt(a/b)`. It keeps the structure of the
formula, so that a plain reading of the text means the same formula.
It is the target format `text`, for callers that consume only text.
Its rules are in [Output style](03-output-style.md#text-output).

### Generated tables

The symbol table is generated from `unicode.xml`, the W3C list of
characters with their LaTeX names, published in the W3C `xml-entities`
repository under the W3C Software Notice and License. A generator run
by maintainers reads a pinned copy of that file and chooses one
command per character. Where the file offers several commands, a short
committed list of choices decides. Only commands that KaTeX and
MathJax both accept are kept. The generated table is committed, and a
check confirms that running the generator again gives the same table.
The table of HTML entity names and the operator dictionary are
generated the same way from the same source. The W3C Software Notice
that covers this data is in the `NOTICE` file and ships with every
package.

## The result

A conversion returns a **result** with four parts:

- **Output**: the formula in the target format. For `latex` it is the
  body, wrapped in delimiters when the option `delimiters` asks for
  them.
- **Display flag**: true for a display formula.
- **Taken from**: where the output came from: `annotation` or
  `alttext` for carried TeX, `markup` for converted markup.
- **Fallbacks**: a list of what could not be converted. Each entry has
  a **code** and a **detail**: the element name, entity, character or
  notation concerned. The list is empty when the output is carried
  TeX.

| Code                   | Meaning                                                    | What the output contains |
|------------------------|------------------------------------------------------------|--------------------------|
| `no-math`              | the input has no `math` element                            | nothing                  |
| `unknown-element`      | an element that is not presentation MathML                 | its text                 |
| `content-markup`       | content markup with no presentation markup beside it       | its text                 |
| `elementary-math`      | `mstack`, `mlongdiv` or one of their parts                 | its text                 |
| `glyph`                | an `mglyph`                                                | its `alt` text           |
| `child-count`          | a layout element with too few or too many children         | empty groups for missing children; extra children after the element |
| `error-element`        | an `merror`                                                | its converted content    |
| `unknown-entity`       | an entity name that HTML does not define                   | the entity as literal text |
| `unmapped-character`   | a character with no LaTeX command                          | the character in text mode |
| `unsupported-notation` | an `menclose` notation with no LaTeX equivalent            | the content without that notation |
| `depth-limit`          | nesting deeper than 256 levels                             | the text of the deeper part |

A conversion always produces a result. No input makes it fail or
produce raw tags. No input makes it **panic**, which in Rust means
stopping abruptly on an internal error.

## Calling mathconv

### Formats and options

The caller names a source format and a target format. They default
to `mathml` and `latex`. Options belong to a format:

| Option               | Format          | Default | Effect |
|----------------------|-----------------|---------|--------|
| `prefer_carried_tex` | `mathml` reader, `latex` writer | off | use carried TeX when present, as described under [Annotations and carried TeX](#annotations-and-carried-tex) |
| `delimiters`         | `latex` writer  | `none`  | `none` writes the body alone; `dollar` wraps it in `$…$` or `$$…$$`, `paren` in `\(…\)` or `\[…\]`, according to the display flag |

Naming an unknown format, or an option that does not belong to the
chosen formats, is an error reported when the converter is made.

### From Python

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

A converter holds its formats and options and cannot be changed after
it is made, so threads may share it. `mathconv.Result` has the
attributes `output`, `display`, `taken_from` and `fallbacks`. Each
fallback is a `mathconv.Fallback` with the attributes `code` and
`detail`.

Making a converter with an unknown format or option raises
`ValueError`. Passing something other than a string to a conversion
raises `TypeError`. Nothing else raises.

### From Rust

The engine crate has the same shape. A `Converter` is made from a
reader choice and a writer choice; each choice is a variant of an
enumeration that carries that format's options. Its `convert` method
takes the input string and a workspace and returns the result. The
result borrows its output from the workspace, so it lives until the
next conversion with that workspace. A further format is a further
variant, and no signature changes.

## Performance

mathconv is designed for throughput, measured as formulas converted
per second on one processor core.

It is fast because:

- the parser looks at each input byte once, and finds markup
  characters with a byte search;
- text is referenced by position and never copied, except where it
  must change;
- the trees are flat arrays of 16-byte nodes, walked by index;
- a workspace reused across conversions removes allocation from the
  steady state;
- all tables are static sorted arrays, searched by binary search, with
  a direct lookup for ASCII characters;
- the writer appends to one output string.

These are never allowed on the conversion path:

- regular expressions;
- memory allocated per node or per character, such as a `Box`, `Vec`
  or `String` for each node;
- hash maps; static sorted tables serve every lookup;
- formatting machinery such as `format!` in loops;
- locks, input and output, logging;
- recursion that is not bounded by the depth limit;
- `unsafe` code;
- anything that can panic, such as unchecked indexing or `unwrap`.

### Threads and the GIL

The engine never starts a thread. It has no global mutable state: the
only shared data are the static tables, which never change. A
conversion touches only its input, its converter and its workspace. A
caller may therefore run conversions on any threads it owns, each
thread with its own workspace.

The Python binding follows these rules:

- **One formula** (`convert`, `result`, `mathconv.convert`): the call
  keeps the GIL. A single conversion is shorter than the cost of
  releasing and retaking the GIL. Each call uses a fresh workspace.
- **A batch** (`convert_batch`, `result_batch`): the binding copies
  all input strings into one buffer while it holds the GIL, releases
  the GIL, converts the formulas one after another on the calling
  thread with one workspace, takes the GIL back, and builds the
  Python results. Other Python threads run during the conversions.

A program that wants several cores calls the batch methods from
several threads of its own, or from several processes.
