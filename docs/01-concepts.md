# Concepts

This document defines the words the rest of the documentation uses.
Later documents rely on these definitions and do not repeat them.

## Formulas and conversion

A **formula** is one piece of mathematics, such as `x² + 1` or a
matrix. mathconv takes one formula written in one format, the
**input**, and writes the same formula in another format, the
**output**. One such run is a **conversion**.

A **character** is one Unicode character. We write characters by their
Unicode number when the shape is unclear: U+03B1 is the Greek letter α.

## MathML

MathML is a markup language for mathematics. A MathML formula is a tree
of **elements**. Each element has a name, may have **attributes**, and
has content: text, other elements, or both.

```xml
<math display="block">
  <mfrac>
    <mi>a</mi>
    <mn>2</mn>
  </mfrac>
</math>
```

Here `math`, `mfrac`, `mi` and `mn` are elements. `display="block"` is
an attribute of `math`. `a` and `2` are text. The elements directly
inside an element are its **children**. The outermost element of a
formula is always `math`. In the written markup, `<mi>` is the
**opening tag** of an `mi` element and `</mi>` its **closing tag**.

### Versions

MathML exists in several versions. mathconv reads all of them:

- **MathML 2** and **MathML 3**, the versions used by most published
  documents.
- **MathML Core**, the part of MathML that web browsers implement.
- **MathML 4**, which builds on MathML Core and MathML 3.

The versions differ in a few elements and attributes. For example,
`mfenced` exists in MathML 2 and 3 and is absent from MathML Core.

### Two ways to write MathML

MathML appears in two forms.

**XML MathML** follows the strict rules of XML. Every element is
closed, and elements belong to the MathML **namespace**, a name that
marks them as MathML. The namespace is declared once, and elements may
carry a short **prefix** that refers to it. Scientific articles in the
JATS format commonly use the prefix `mml:`:

```xml
<mml:math xmlns:mml="http://www.w3.org/1998/Math/MathML">
  <mml:mi>x</mml:mi>
</mml:math>
```

XHTML pages use XML MathML too.

**HTML5 MathML** is MathML written directly into an HTML page. It has
no namespaces or prefixes. HTML lets authors leave some elements
unclosed, and real pages contain mistakes such as missing closing tags
or tags closed in the wrong order. mathconv reads both forms and
tolerates these mistakes.

### Entities and character references

Markup can name a character instead of writing it. An **entity** names
it with a word: `&alpha;` is α. A **character reference** names it by
number: `&#945;` and `&#x3B1;` are both α. HTML defines more than two
thousand entity names, and HTML5 MathML uses them freely.

### Presentation and content markup

**Presentation markup** describes how a formula looks: which symbols
appear and where they sit. The example above, with `mfrac`, is
presentation markup.

**Content markup** describes what a formula means, such as "apply
addition to a and b":

```xml
<apply><plus/><ci>a</ci><ci>b</ci></apply>
```

mathconv converts presentation markup. Documents that carry content
markup usually carry presentation markup next to it, and mathconv then
uses the presentation markup.

### Token elements

**Token elements** hold text. Each holds one symbol, name or number:

| Element  | Holds                                                         |
|----------|---------------------------------------------------------------|
| `mi`     | an identifier: a variable or a name, such as `x` or `sin`     |
| `mn`     | a number, such as `3.14`                                      |
| `mo`     | an operator: `+`, `=`, a bracket, a comma, a large symbol such as `∑` |
| `mtext`  | ordinary text, such as `if`                                   |
| `ms`     | a quoted string literal                                       |
| `mspace` | blank space of a given width; it holds no text                |
| `mglyph` | a character drawn from an image                               |

### Layout elements

**Layout elements** arrange other elements:

| Element                         | Arrangement                                   |
|---------------------------------|-----------------------------------------------|
| `mrow`                          | a horizontal row of children                  |
| `mfrac`                         | a fraction: numerator over denominator        |
| `msqrt`, `mroot`                | a square root, a root with an index           |
| `msub`, `msup`, `msubsup`       | a base with a subscript, superscript or both  |
| `mmultiscripts`                 | a base with several scripts, also on the left |
| `munder`, `mover`, `munderover` | a base with something set below, above or both |
| `mfenced`                       | children between brackets                     |
| `menclose`                      | a child inside a box, circle, strike or line  |
| `mtable`, `mtr`, `mlabeledtr`, `mtd` | a table, its rows and its cells          |
| `mstyle`, `mpadded`             | style and size settings for the children      |
| `mphantom`                      | children that take up space but are invisible |
| `merror`                        | children shown as an error message            |
| `maction`                       | alternatives, one of which is shown           |
| `semantics`                     | one formula plus other descriptions of it     |

MathML also has **elementary math** elements (`mstack`, `mlongdiv` and
their parts) for arithmetic laid out as in school, such as long
division.

### Rows

Many elements treat their children as a **row**: the children are
placed left to right. `math`, `mrow`, `msqrt` and `mtd` do this. When
an element expects exactly one child in a position, a row of several
children in that position counts as one.

### Operators

MathML defines an **operator dictionary**. For each operator character
it lists default properties: how much space surrounds it, whether it
stretches to the height of its neighbours (as tall brackets do),
whether it is a **large operator** such as `∑`, and whether it is a
**fence** (an opening or closing bracket).

An operator's properties depend on its **form**, which follows from
its position in its row: the first item is in **prefix** form, the last
in **postfix** form, and any other in **infix** form. A minus sign
before `x` is prefix; between `a` and `b` it is infix. The `form`
attribute sets the form directly.

**Invisible operators** are characters that carry meaning and display
as nothing: function application (U+2061), invisible times (U+2062),
invisible separator (U+2063) and invisible plus (U+2064).

### Mathematical variants

The `mathvariant` attribute selects a letter style, such as `bold`,
`italic`, `double-struck` (ℝ) or `fraktur` (𝔤). By default a
one-letter identifier is italic and a longer one, such as `sin`, is
upright. Unicode also contains letters with these styles built in,
such as 𝐱 (bold x) and ℝ (double-struck R).

### Flattened text

The **flattened text** of an element is all text inside it, at any
depth, in reading order, with runs of whitespace reduced to
one space. The flattened text of
`<apply><plus/><ci>a</ci><ci>b</ci></apply>` is `ab`.

## LaTeX

**TeX** is a typesetting system. **LaTeX** is the set of conventions
built on TeX that most people use to write mathematics. In this
documentation, "LaTeX" means LaTeX formula notation.

```latex
\frac{a}{2} + x^2
```

- A **command** starts with a backslash. A **control word** is a
  backslash followed by letters, such as `\frac`. A **control symbol**
  is a backslash followed by one other character, such as `\,` or
  `\{`. A control word ends at the first character that is not a
  letter, so `\alpha x` is α times x, and `\alphax` is an unknown
  command.
- Braces make a **group**: `{a+b}` is one unit. A command takes its
  **arguments** as groups: `\frac{a}{2}` has the arguments `a` and `2`.
- `_` starts a subscript and `^` starts a superscript.
- An **environment** is a region between `\begin{name}` and
  `\end{name}`. Tables use environments such as `matrix`. Inside them,
  `&` separates cells and `\\` ends a row.
- Formulas are set in **math mode**: letters are italic and spaces in
  the source are ignored. `\text{...}` switches to **text mode**, where
  letters are upright and spaces count.
- **Delimiters** mark where a formula starts and ends inside a
  document: `$` or `\(` and `\)` around an inline formula, `$$` or
  `\[` and `\]` around a display formula. The formula without its delimiters is its
  **body**.

**KaTeX** and **MathJax** are the two programs most often used to show
LaTeX formulas in web browsers. Each understands a part of LaTeX, and
the parts differ. LaTeX that mathconv converts is always accepted by
both.

## Display and inline formulas

An **inline formula** sits inside a line of text, like `x²` here. A
**display formula** stands on its own line, usually centred, with
larger symbols. In MathML a formula is a display formula when its
`math` element has `display="block"`, or `mode="display"` in documents
written for MathML 1. Otherwise it is inline. mathconv reports this as
the **display flag** of its result.

## Carried TeX

Many MathML formulas were produced from LaTeX and keep that LaTeX next
to the markup. It appears in two places:

- In an **annotation**. A `semantics` element holds the formula and,
  after it, `annotation` elements with other descriptions. An
  annotation whose `encoding` attribute names TeX, such as
  `application/x-tex`, holds the source LaTeX:

  ```xml
  <math>
    <semantics>
      <msup><mi>x</mi><mn>2</mn></msup>
      <annotation encoding="application/x-tex">x^2</annotation>
    </semantics>
  </math>
  ```

- In the **`alttext`** attribute of the `math` element:
  `<math alttext="x^2">`.

Annotations can also hold other notations, such as the formats of the
MathType and WIRIS equation editors or of StarMath, and an
`annotation-xml` element can hold markup, such as the presentation
markup of a formula given in content markup. mathconv never copies
annotations in other notations to its output.

LaTeX found in either place is **carried TeX**. mathconv can return the
carried TeX instead of converting the markup. This is an option of the
conversion, explained in the next document, and it is off unless the
caller turns it on.

Carried TeX is returned as its author wrote it. The canonical style
and the acceptance by KaTeX and MathJax, described below and in the
later documents, apply to converted output.

## Fallback

mathconv converts every element it knows. When it meets an element it
cannot convert, such as content markup or `mstack`, it writes the
text inside the element in its place, together with any structure
inside it that it can convert. This is a **fallback**. The
result lists every fallback with a code that says what happened, so
that a caller can count, inspect or discard such formulas.

The output never contains **raw tags**, meaning markup such as `<mi>`
or `</mrow>`. A fallback always produces text.

## Canonical output

Many LaTeX strings show the same formula: `x^2`, `x^{2}` and
`x^{ 2 }` all show x². When mathconv converts a formula, it writes
exactly one of them, chosen by a fixed set of style rules that follow
how careful people write LaTeX by hand. The output is **canonical**:
formulas with the same structure produce the same LaTeX, whatever
tool or author wrote the MathML. The style rules are listed in
[Output style](03-output-style.md).

## The library

mathconv has two parts:

- The **engine** is a library written in Rust. A Rust library is
  called a **crate**.
- The **Python package** is what users install. It contains the
  engine, compiled for the user's platform, and a thin **binding**
  that lets Python call it. A **wheel** is a prebuilt package that pip
  installs without compiling anything.

Python runs its code under the **GIL**, the global interpreter lock:
only one thread runs Python code at a time. Code written in another
language can **release** the GIL while it works, so that other Python
threads run in the meantime, and then take it back before returning
results to Python.
