# How conversion works

## Readers, writers and the math tree

mathconv is a set of readers and writers around one shared data
structure, the **math tree**, which describes the structure of a
formula, such as "a fraction whose numerator is x", without reference
to any format.

- A **reader** takes one formula in its source format and produces a
  math tree.
- A **writer** takes a math tree and produces the formula in its target
  format.

A conversion picks one reader and one writer. Every reader works with
every writer, because they meet only in the math tree.

## The stages

A conversion runs in four stages. Each stage receives one piece of
data, produces the next, and knows nothing about the stages around it.

```
input string
    │  1. parse     (reader)
    ▼
syntax tree
    │  2. lower     (reader)
    ▼
math tree
    │  3. rewrite   (shared by all conversions)
    ▼
math tree
    │  4. write     (writer)
    ▼
output string
```

- **Parse** turns the input string into a **syntax tree**: the
  structure of the input in the terms of its own format, such as MathML
  elements and attributes.
- **Lower** turns the syntax tree into a math tree. It settles every
  default of the format, so that later stages never look at the source
  format again.
- **Rewrite** normalises the math tree, so that writers see one shape
  for each kind of formula.
- **Write** turns the math tree into the output, in one fixed style, so
  that equal trees give equal strings.

When the caller prefers carried TeX and the input has suitable carried
TeX, the conversion returns it after parsing and skips the other
stages.

Each stage records the fallbacks it makes. A reader also reports the
display flag and any carried TeX it found. Its math tree is **valid**:
every node has the children its kind requires, as listed below. A
writer handles every kind of node.

A further source format is a further reader; a further target format is
a further writer. The caller names formats by their names, so no
function signature changes. When a format needs something the math
tree cannot express, the math tree changes for everyone: a kind of node
is reshaped or added, and every reader and writer is updated in the
same change. Every writer always knows every kind.

## The math tree

The math tree is a closed set of node kinds. A node has fields and an
ordered list of children; the meaning of each child comes from its
position. An **empty row** (a `Row` with no children) in a position
means "nothing here": a missing superscript, a missing root index.

| Kind        | Fields                                      | Children, by position |
|-------------|---------------------------------------------|-----------------------|
| `Token`     | class, text, variant, operator properties   | none                  |
| `Text`      | text, variant                               | none                  |
| `Row`       |                                             | any number of nodes   |
| `Fraction`  | line: normal or none                        | numerator, denominator |
| `Script`    | number of right pairs, number of left pairs | base, then each right pair (subscript, superscript), then each left pair |
| `UnderOver` | accent below, accent above, movable limits  | base, below, above    |
| `Root`      |                                             | radicand, index       |
| `Fence`     | stretchy                                    | opening `Token`, content `Row`, closing `Token` |
| `Table`     | role, column alignments, lines              | the cells, row by row |
| `Enclosure` | set of notations                            | content               |
| `Space`     | width                                       | none                  |
| `Phantom`   | shown, kept dimensions                      | content               |
| `Verbatim`  | notation, form, head, argument brackets     | arguments, then the body of an environment |
| `Unknown`   |                                             | any number of nodes   |

- **`Token`** is one token. Its **class** is *identifier* (`x`),
  *number* (`3.14`), *operator* (`+`, `(`, `∑`) or *function name*.
  Its **variant** is the letter style. An operator carries its form and
  its operator properties.
- **`Text`** is ordinary text, such as `if`.
- **`Row`** is a sequence of nodes placed left to right. It also serves
  as each cell of a table.
- **`Fraction`** has line *none* when it is drawn without a line, as a
  binomial coefficient is.
- **`Script`** holds scripts in pairs of a subscript and a superscript;
  a missing script in a pair is an empty row.
- **`UnderOver`** holds what is set below and above its base. The
  accent flags say whether each is an accent.
- **`Root`** has an empty index for a square root.
- **`Fence`** is content between an opening and a closing delimiter,
  each a `Token`; a token with empty text means no delimiter on that
  side. Separators, such as commas, are tokens in the content.
- **`Table`** has the **role** *matrix* (a grid of entries) or
  *equations* (lines of a multi-line formula, aligned at their
  relations). Its children are the cells of the first row from left to
  right, then those of the second row, and so on; the number of columns
  and each column's alignment and line come from the table's layout.
  Every row has one cell per column, so a row that is shorter in the
  source has empty cells at its end. A cell is any node, and an empty
  `Row` is an empty cell.
- **`Enclosure`** is content with MathML `menclose` notations drawn
  around or across it, such as a box or a diagonal strike.
- **`Space`** has a width in eighteenths of an em, the unit in which
  LaTeX defines its spacing commands; an em is the font size. Negative
  widths are allowed.
- **`Phantom`** sets separately whether the content is **shown** and
  which of its width, height and depth take up space.
- **`Verbatim`** is reserved for readers of notations such as LaTeX.
  It keeps a command or environment as written: its **head** (the
  command or environment name) and the brackets around each argument,
  with the arguments themselves converted. No current reader produces
  it.
- **`Unknown`** is content that could not be converted. Its children
  are whatever could be lowered from inside it. Writers write it like a
  row; it keeps the fallback visible in the tree.

### Storage

The math tree is one array of 16-byte nodes in **pre-order**: each
node comes directly before its children, and its children before its
next sibling. Each node records the index just past its last
descendant, so the first child of node `i` is node `i + 1`, and the
next sibling of a child `c` is at the index recorded in `c`.

A node refers to its text by offset and length, into the input string
or, for text that differs from the input (decoded entities, flattened
text, added quotes), into one **scratch buffer**. Data too large for a
node, such as the column alignments of a table, sits in a side array.
All arrays and buffers belong to the workspace, which each conversion
clears and reuses.

This layout serves throughput. The parser reads the input in one
forward pass and recognises each element and attribute name once;
text is never copied unless it changes; trees are walked by
index; a reused workspace removes allocation once it has grown to fit
the largest formula; every table is a static sorted array; and the
writer appends to one output string.

## The MathML reader

### Parse

The MathML parser produces the **MathML tree**: the elements of the
first `math` element, with their names, attributes and text, stored
like the math tree. It is hand-written, works on the bytes of the
input, and finds the next `<` or `&` with a byte search. It reads XML
and HTML5 MathML and repairs real-world mistakes by these rules:

- **Names.** A prefix such as `mml:` is removed. Names are compared
  without regard to case. Namespace declarations are ignored.
- **Attributes.** Values may be in double, single or no quotes. An
  attribute without a value has the empty value.
- **Entities.** Every HTML entity name and character reference is
  replaced by its character. An undefined entity name is kept as
  literal text, such as `&foo;`, with the fallback `unknown-entity`.
- **Closing tags.** A closing tag closes the nearest open element with
  its name and every element opened inside it. A closing tag with no
  open element of its name is ignored. The end of the input closes
  every open element.
- **Token elements.** A token element holds only text. The opening tag
  of any MathML element closes an open token element. Other markup
  inside a token element, such as an HTML `<b>`, adds its text to the
  token.
- **Everything else.** Comments, processing instructions and
  declarations are skipped. The text of a `CDATA` section is text.
  Anything before the first `math` element or after its end is ignored.

Input with no `math` element ends the conversion here, with the
fallback `no-math`.

### Carried TeX

A `semantics` element holds one formula as its first child, followed
by annotations: `annotation` elements with text and `annotation-xml`
elements with markup, each naming its notation in its `encoding`
attribute.

**The formula to convert** is the first child of `semantics` when that
is presentation markup. When it is content markup, the first
`annotation-xml` with the encoding `MathML-Presentation` or
`application/mathml-presentation+xml` is the formula. When neither
exists, the first child is the formula and its content markup becomes a
fallback.

**Carried TeX** is the text of an `annotation` whose encoding is one of
`application/x-tex`, `application/x-latex`, `application/tex`,
`text/x-tex`, `text/x-latex`, `text/tex`, `TeX` or `LaTeX`, compared
without regard to case and surrounding spaces. It counts only when its
`semantics` covers the whole formula: it is the only child of `math`,
or the only child of an `mrow` that is the only child of `math`. The
`alttext` attribute of `math` is the other place for carried TeX.

With `prefer_carried_tex`, the conversion takes the first suitable
source in this order: the TeX annotation, `alttext`, the markup.
Carried TeX is prepared by removing surrounding whitespace and one pair
of surrounding delimiters (`$…$`, `$$…$$`, `\(…\)` or `\[…\]`). It is
suitable when the prepared text is not empty and contains no raw tag
and no control character. When the output gets delimiters, it must
also leave the closing delimiter working: it may not end in an
unpaired backslash or hold an unescaped `%`, and between dollar signs
it may not hold an odd number of unescaped `$`. The parser looks for
carried TeX only when the conversion prefers it.

### Lower

Each MathML element becomes one node of the math tree, or disappears
into its parent, by a fixed table:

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
| `maligngroup`, `malignmark`    | nothing                                         |
| `mphantom`                     | `Phantom`, hidden, keeping all dimensions       |
| `maction`                      | the child it shows: the one `selection` counts from 1 for a toggle, else the first |
| `semantics`                    | the formula chosen as described above           |
| `mglyph`                       | `Unknown` holding the `alt` text; code `glyph`  |
| content markup                 | `Unknown`; code `content-markup`                |
| elementary math                | `Unknown`; code `elementary-math`               |
| any other element              | `Unknown`; code `unknown-element`               |

The reader converts every element of this table except the following,
which it lowers as an `Unknown` with the code `unknown-element`:

- under and over: `munder`, `mover`, `munderover`;
<<<<<<< HEAD
- style and the remaining elements: `menclose`, `mphantom`, `maction`,
  `ms`, `mspace`.
=======
- tables: `mtable`, `mtr`, `mlabeledtr`, `mtd`.
>>>>>>> b6eea5b (Lower and write spacing, strings, phantoms, enclosures and actions)

An `Unknown` node holds the children of its element, lowered by the
same table. Text directly inside the element, or directly inside a row
such as `math` or `mrow`, becomes one token per character: digits are
numbers, letters are identifiers, other characters are operators, and
whitespace is dropped. Only the outermost `Unknown` of a nested group
records a fallback.

Lowering also settles what MathML leaves to defaults:

- **Variants.** Each token gets an explicit variant. A one-letter
  identifier without `mathvariant` is italic; a longer one is normal
  (upright). A `mathvariant` on `mstyle` applies to the tokens inside
  that have none of their own. A styled Unicode letter in any token or
  in loose text becomes the plain letter with its variant: 𝐱 becomes
  `x` in bold. A token that mixes styled and other characters becomes a
  row of one node per run, so `𝐱y` becomes a bold `x` and an italic
  `y`.
- **Characters left out.** Control characters other than tab, line
  feed and carriage return, and the byte order mark U+FEFF, are left
  out of every token and of loose text. Invisible operators are left
  out of `mi` and `mn`, where they mean nothing.
- **Operators.** Each operator token gets its form from its position or
  its `form` attribute, and its properties from the operator
  dictionary, adjusted by the `stretchy`, `largeop`, `movablelimits`,
  `fence`, `separator` and `accent` attributes. When the dictionary
  lists the operator only in other forms, the entry of the first of
  infix, postfix and prefix that it lists applies. An operator the
  dictionary does not list gets the space of a relation, 5 eighteenths
  of an em on each side, in infix form and no space in prefix or
  postfix form.
- **Child counts.** A layout element with too few children gets empty
  rows in the missing positions; extra children are placed in a row
  after the node. Both record `child-count`. Whitespace and annotations
  between the children are not children; other text directly inside the
  element is one child, a row with one token per character. An `msqrt`
  takes any number of children as the row of its radicand, so it never
  records `child-count`.
- **Combining marks.** A token ending in a combining accent, such as
  `x` followed by U+0302, becomes an `UnderOver` with the accent above.
- **Accents.** An item set above a base is an accent when the `accent`
  attribute of `mover` or `munderover` says `true`. Without the
  attribute, it is an accent when it is an operator whose dictionary
  entry has the accent property, as `^` and `¯` have. `accentunder`
  decides the same for the item below.
- **Scripts.** `msub`, `msup` and `msubsup` become a `Script` with one
  right pair; the script the element lacks is an empty row. In
  `mmultiscripts`, the pairs before `mprescripts` are right pairs and
  those after it left pairs, and `none` is an empty row. A script
  position with no child, such as the second script of an odd count, is
  an empty row, and a base-less `mmultiscripts` has an empty base; a
  second `mprescripts` is left out. Each records `child-count`. A
  `none` outside `mmultiscripts` is an empty row, and an `mprescripts`
  outside it is unknown content.
- **Fraction lines.** A `linethickness` of zero, in any unit, gives a
  fraction without a line; any other value gives a normal line.
  `bevelled` is dropped: a bevelled fraction is a fraction.
- **Space elements.** An `mspace` becomes a `Space` of its `width`,
  0 when it has none. A width is a number with a unit (`em`, `ex`,
  `px`, `pt`, `pc`, `in`, `cm`, `mm` or `q`) or a named width
  (`thinmathspace` and the others up to `veryverythickmathspace`, each
  also with `negative` before it). A 16-pixel em is 12 points, an ex is
  half an em, and an inch is 96 pixels. A number without a unit is in
  em. The width is rounded to the nearest eighteenth of an em, halves
  toward zero. A length not listed here, such as a percentage, is 0.
  A `linebreak` of `newline` or `indentingnewline` makes the space at
  least one quad wide, so that what it divides stays apart; every other
  `linebreak` value is dropped.
- **Enclosures.** An `menclose` becomes an `Enclosure` of the notations
  its `notation` attribute lists, `longdiv` when the attribute is
  missing. A word that names no notation is ignored.
- **Quotes.** An `ms` becomes `Text` with `lquote` before and `rquote`
  after its content, `"` for each that is missing.
- **Space characters.** An `mo` or `mtext` holding only space
  characters becomes a `Space` of their total width: U+2009 thin space
  is 3 eighteenths of an em, U+2003 em space is 18. A `Space` is at
  most 32 em wide in either direction; a wider one is cut to 32 em.
- **Fences.** An `mfenced` becomes a `Fence` of stretchy delimiters
  around a row of its children. The `open` and `close` attributes give
  the delimiters, `(` and `)` by default; whitespace around the value is
  removed, and an empty value means no delimiter on that side. Each
  character of `separators`, whitespace ignored, is the separator
  between the next two children, the last one repeating for the
  children after it; the default is `,`, and an empty value means no
  separators. A delimiter or separator is one token, whatever it is.
- **Tables.** A table has the role *equations* when it has
  `displaystyle="true"`, or when it has at least two columns and its
  columns alternate right and left: the first, third and every odd
  column aligned right, the others left. Any other table is a
  *matrix*. The cells of a table are the `mtd` elements of its `mtr`
  and `mlabeledtr` rows. The label of an `mlabeledtr`, its first child,
  is not a cell: it is left out, and the lowering step records its
  characters as `table-labels`. Markup that is not well formed still
  gives a grid. Elements directly inside an `mtable` that are not rows
  form one row together, each `mtd` among them or other element being a
  cell, and so do the elements directly inside an `mtr`, where an
  element other than `mtd` is the content of one cell. A row or an
  `mtd` outside a table is a table of that row, or a row. The number of
  columns is that of the longest row, and a shorter row gets empty cells
  at its end. A table with no cell is an empty row. `columnalign`
  gives the alignment of each column, `columnlines` the line after each
  column and `rowlines` the line after each row, each as a list whose
  last item stands for the items beyond it; an alignment other than
  `left` or `right` is centred, and any line other than `solid` or
  `dashed` is none. In a table of equations, columns in front that are
  empty in every row are left out, up to the first column that is
  aligned right: such an empty column carries nothing, and a right
  aligned one holds the left sides of aligned equations.
- **Dropped settings.** Colours, sizes, `lspace` and `rspace`, `mpadded`
  dimensions, `scriptlevel`, `displaystyle` (once tables have their
<<<<<<< HEAD
  role), line breaks and table row labels are dropped. Of a table
  the settings `rowalign`, `align`, `frame`, spacing, widths, spans and
  the `columnalign` of a row or a cell are dropped as well.
=======
  role) and table row labels are dropped.
>>>>>>> b6eea5b (Lower and write spacing, strings, phantoms, enclosures and actions)
- **Errors.** An `merror` keeps its content and records
  `error-element`.
- **Depth.** Elements nested deeper than 256 levels become one
  `Unknown` holding their flattened text as one token per character,
  with `depth-limit`. This bound keeps every later stage within a known
  amount of stack. The parser keeps no element below that depth: the
  text of deeper markup joins the deepest element it keeps, and each
  closing tag of deeper markup is absorbed, so deep markup takes time
  in proportion to its length.

## Rewrite

The rewrite stage is an ordered list of **rules**. A rule is a hook
that one shared walker calls for every node: it keeps the node, drops
it, replaces its kind, unwraps it so that its children take its place,
or makes it the first delimiter of a new node that encloses the
siblings up to a later one. The walker writes the changed copy into a second array of the
workspace, and the two arrays then swap roles for the next rule. A
dropped node leaves what its position requires: nothing in a row, a
delimiter with empty text in a fence, an empty row anywhere else. A
rule also states whether the tree holds anything it changes; when
nothing does, the rule is skipped. A rule:

- is stated in terms of the math tree only;
- does one job, relying only on the rules before it;
- gives the same tree when applied to its own output;
- produces a valid tree;
- records every token character it removes, so that tests can account
  for all input characters; the walker records the characters of every
  node a rule drops.

The rules run in this order:

1. **Unwrap single-line tables.** A table of one cell is replaced by
   its cell. A table of equations with one row is replaced by a row of
   its cells. Such a table only wraps an equation, or splits one at its
   relation sign.
2. **Flatten rows.** A row inside a row is replaced by its children. A
   row with one child, in a place where any node may stand, is replaced
   by that child. The root, the content of a fence and the cells of a
   table stay rows, and a row of several items that is the argument of
   a script, a fraction or another fixed place stays one item. The
   operators among the moved children take the form their new position
   in the row gives them, as lowering gives it, unless a `form`
   attribute stated it: `<mi>a</mi><mrow><mo>-</mo><mi>b</mi></mrow>` is
   `a - b`, as in the flat markup.
3. **Recognise function names.** An upright identifier that spells a
   known function name, such as `sin`, becomes a function name. So does
   any other upright identifier of at least two ASCII letters that
   function application (U+2061) follows, such as `sgn`. A run of
   one-letter identifiers becomes one function name when the whole run
   spells a known function name and function application follows it,
   so `s`, `i`, `n` and U+2061 give `sin`, while `x`, `s`, `i`, `n` and
   U+2061 stay four identifiers. Function application at the end of a
   token's own text, as in `<mi>log⁡</mi>`, counts as following it and
   is removed there; a separate function application is left for the
   next rule. A token of an `mo` that holds only letters, as in
   `<mo>max⁡</mo>`, is read like an identifier. An identifier that is
   not upright, such as one in the italic or bold variant, is never a
   function name.
4. **Drop invisible operators.** Tokens holding only invisible
   operators are removed. This runs after function names are
   recognised, because recognition reads function application.
5. **Pair fences.** In a row, an opening bracket operator and the
   closing one after it become a `Fence` around the nodes between them.
   The brackets are `(` `)`, `[` `]`, `{` `}`, `⟨` `⟩`, `⌈` `⌉` and
   `⌊` `⌋`. A closing bracket pairs with the nearest open one that it
   can close: the same kind, or, for round and square brackets, either
   of the two, so that the half-open intervals `[a, b)` and `(a, b]`
   pair. A closing bracket that cannot close the nearest open one, and
   an opening bracket that is never closed, stay as written, as does
   the reversed interval `]a, b[`. The fence stretches when both
   brackets do.

   The vertical bars `|` and `‖` open and close with the same
   character. A bar opens at the start of a row or after an operator
   other than a closing bracket. After anything else it closes the open
   bar of its own kind, when the nearest open delimiter is one, and
   otherwise stays a lone bar; a bar that opens and is never closed
   stays a lone bar too. A lone bar gets the form its place gives it:
   infix between two items, postfix after an item at the end of a
   group, and prefix elsewhere. The writers set a bar in infix form
   apart as a bar between items.

## The writers

The **LaTeX writer** walks the math tree once, appending to the output
string, and looks up the command for each character in the symbol
table. Its rules are in [LaTeX style](04-latex-style.md).

The **text writer** writes readable plain Unicode text on one line,
such as `x^2 + 1`. Its rules are in [Text style](05-text-style.md).
