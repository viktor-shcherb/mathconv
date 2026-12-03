# Concepts

This document defines the words the other documents use. They rely on
these definitions and do not repeat them.

## Formulas and formats

A **formula** is one piece of mathematics, such as `x² + 1` or a
matrix. A **format** is a way of writing formulas, such as MathML or
LaTeX. mathconv takes one formula written in its **source format**, the
**input**, and writes the same formula in its **target format**, the
**output**. One such run is a **conversion**.

A **character** is one Unicode character. Where its shape is unclear,
it is written by its Unicode number: U+03B1 is the Greek letter α.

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

Here `math`, `mfrac`, `mi` and `mn` are elements, `display="block"` is
an attribute of `math`, and `a` and `2` are text. The elements directly
inside an element are its **children**. The outermost element of a
formula is `math`. In the written markup, `<mi>` is the **opening tag**
of an `mi` element and `</mi>` its **closing tag**.

MathML exists in several versions (MathML 2, 3 and 4, and MathML Core,
the part browsers implement); mathconv reads all of them.

### XML and HTML5 MathML

**XML MathML** follows the strict rules of XML: every element is
closed, and elements belong to the MathML **namespace**, which they may
name through a short **prefix** such as `mml:` in `<mml:mi>`. Scientific
articles and XHTML pages use it. **HTML5 MathML** is written directly
into an HTML page, without namespaces or prefixes; HTML lets authors
leave some elements unclosed, and real pages also contain mistakes such
as tags closed in the wrong order. mathconv reads both forms and
tolerates these mistakes.

Markup can name a character instead of writing it. An **entity** names
it with a word: `&alpha;` is α. A **character reference** names it by
number: `&#945;` and `&#x3B1;` are both α.

### Presentation and content markup

**Presentation markup** describes how a formula looks: which symbols
appear and where they sit. The example above is presentation markup.
**Content markup** describes what a formula means, such as "apply
addition to a and b": `<apply><plus/><ci>a</ci><ci>b</ci></apply>`.
mathconv converts presentation markup.

### Tokens

**Token elements** hold text:

| Element  | Holds                                                     |
|----------|-----------------------------------------------------------|
| `mi`     | an identifier: a variable or a name, such as `x` or `sin` |
| `mn`     | a number, such as `3.14`                                  |
| `mo`     | an operator: `+`, `=`, a bracket, a comma, `∑`            |
| `mtext`  | ordinary text, such as `if`                               |
| `ms`     | a quoted string literal                                   |
| `mspace` | blank space of a given width; it holds no text            |
| `mglyph` | a character drawn from an image                           |

One `mi`, `mn` or `mo` element is one **token**, whatever the length of
its text: `<mi>sin</mi>` is one token, and so is `<mn>3.14</mn>`.

### Layout elements

**Layout elements** arrange other elements:

| Element                         | Arrangement                                    |
|---------------------------------|------------------------------------------------|
| `mrow`                          | a horizontal row of children                   |
| `mfrac`                         | a fraction: numerator over denominator         |
| `msqrt`, `mroot`                | a square root; a root with an index            |
| `msub`, `msup`, `msubsup`       | a base with a subscript, superscript or both   |
| `mmultiscripts`                 | a base with several scripts, also on the left  |
| `munder`, `mover`, `munderover` | a base with something set below, above or both |
| `mfenced`                       | children between brackets                      |
| `menclose`                      | a child inside a box, circle, strike or line   |
| `mtable`, `mtr`, `mlabeledtr`, `mtd` | a table, its rows and its cells           |
| `mstyle`, `mpadded`             | style and size settings for the children       |
| `mphantom`                      | children that take up space but are invisible  |
| `merror`                        | children shown as an error message             |
| `maction`                       | alternatives, one of which is shown            |
| `semantics`                     | one formula plus other descriptions of it      |

MathML also has **elementary math** elements (`mstack`, `mlongdiv` and
their parts) for arithmetic laid out as in school.

Many elements treat their children as a **row**, placed left to right:
`math`, `mrow`, `msqrt` and `mtd` do this. Where an element expects one
child in a position, a row of several children there counts as one.

The parts of a layout have names. In `x²` the **base** is `x` and the
**script** is `2`; a script is a **subscript** or a **superscript**, on
the right of the base or, in `mmultiscripts`, also on the left. In `√x`
and `∛x`, `x` is the **radicand** and `3` is the **index**. An
**accent** is a mark set directly above or below a base, such as the
hat in `x̂` or the bar in `x̄`.

### Operators

Operators include **relations** such as `=` and `<` and **binary
operators** such as `+`. MathML defines an **operator dictionary** that
lists, for each operator character, default properties:

- the space around it;
- **stretchy**: it grows to fit its content, as tall brackets grow to
  the height of a fraction and an arrow grows to the width of a label;
- **large operator**: it is drawn larger, as `∑` and `∫` are;
- **movable limits**: the items set below and above it, its
  **limits**, move to script positions in an inline formula, as the
  limits of `∑` do;
- **fence**: it is an opening or closing bracket;
- **separator**: it separates items, as a comma does;
- **accent**: when set above or below a base, it is an accent.

An operator's properties depend on its **form**, which follows from its
position in its row: the first item is in **prefix** form, the last in
**postfix** form, and any other in **infix** form. A minus sign before
`x` is prefix; between `a` and `b` it is infix. The `form` attribute
sets the form directly. When the dictionary lists an operator only in
another form, that form's properties apply: `=` at the start of a row
is still spaced as a relation.

**Invisible operators** carry meaning and display as nothing: function
application (U+2061), invisible times (U+2062), invisible separator
(U+2063) and invisible plus (U+2064).

### Letter styles

The `mathvariant` attribute selects a letter style, such as `bold`,
`double-struck` (ℝ) or `fraktur` (𝔤). A one-letter identifier is italic
by default and a longer one, such as `sin`, is upright. Unicode also
has letters with a style built in, such as 𝐱 (bold x).

### Flattened text

The **flattened text** of an element is all text inside it, at any
depth, in reading order, with runs of whitespace reduced to one space.
The flattened text of `<apply><plus/><ci>a</ci><ci>b</ci></apply>` is
`ab`.

## LaTeX

**LaTeX** is the notation most people use to write mathematics, built
on the typesetting system **TeX**. Here "LaTeX" means LaTeX formula
notation.

```latex
\frac{a}{2} + x^2
```

- A **command** starts with a backslash. A **control word** is a
  backslash followed by letters, such as `\frac`. A **control symbol**
  is a backslash followed by one other character, such as `\,`. A
  control word ends at the first character that is not a letter, so
  `\alpha x` is α times x, and `\alphax` is an unknown command.
- Braces make a **group**: `{a+b}` is one unit. A command takes its
  **arguments** as groups: `\frac{a}{2}` has the arguments `a` and `2`.
- `_` starts a subscript and `^` a superscript.
- An **environment** is a region between `\begin{name}` and
  `\end{name}`. Tables use environments such as `matrix`; inside them
  `&` separates cells and `\\` ends a row.
- Formulas are set in **math mode**, where letters are italic and
  spaces in the source are ignored. `\text{…}` switches to **text
  mode**, where letters are upright and spaces count.
- **Delimiters** mark where a formula starts and ends inside a
  document: `$…$` or `\(…\)` around an inline formula, `$$…$$` or
  `\[…\]` around a display formula. The formula without its delimiters
  is its **body**.

**KaTeX** and **MathJax** are the two programs most often used to show
LaTeX in web browsers. Each understands a part of LaTeX, and the parts
differ.

The **symbol table** of mathconv gives, for each character that LaTeX
writes as a command, the one command mathconv uses for it, such as
`\leq` for ≤.

### Function names

A **function name** is a name written upright before its argument, such
as `sin` in `sin x`. The **known function names** are those that both
KaTeX and MathJax define as operator commands:

`arccos`, `arcsin`, `arctan`, `arg`, `cos`, `cosh`, `cot`, `coth`,
`csc`, `deg`, `det`, `dim`, `exp`, `gcd`, `hom`, `inf`, `ker`, `lim`,
`liminf`, `limsup`, `ln`, `log`, `max`, `min`, `Pr`, `sec`, `sin`,
`sinh`, `sup`, `tan`, `tanh`.

## Display and inline formulas

An **inline formula** sits inside a line of text. A **display formula**
stands on its own line, usually centred, with larger symbols. In MathML
a formula is a display formula when its `math` element has
`display="block"`, or `mode="display"` in documents written for
MathML 1; otherwise it is inline. The **display flag** of a conversion
is true for a display formula.

## Carried TeX

Many MathML formulas were produced from LaTeX and keep that LaTeX
beside the markup: in an `annotation` element inside `semantics`, or in
the `alttext` attribute of `math`.

```xml
<math>
  <semantics>
    <msup><mi>x</mi><mn>2</mn></msup>
    <annotation encoding="application/x-tex">x^2</annotation>
  </semantics>
</math>
```

LaTeX found in either place is **carried TeX**. On request, mathconv
returns the carried TeX, as its author wrote it, instead of converting
the markup. Annotations in other notations, such as those of equation
editors, never reach the output.

## Fallback and raw tags

When mathconv meets an element it cannot convert, such as content
markup or `mstack`, it writes the text inside the element in its place,
together with any structure inside it that it can convert. This is a
**fallback**. Each fallback is recorded with a code that says what
happened.

A **raw tag** is a sequence that looks like markup: `<` followed by a
letter, `/`, `!` or `?`, as in `<mi>` or `</mrow>`. The output of
mathconv never contains a raw tag, whatever the input.

## Canonical output

Many LaTeX strings show the same formula: `x^2`, `x^{2}` and `x^{ 2 }`
all show x². A conversion writes exactly one of them, chosen by fixed
style rules that follow how careful people write LaTeX by hand. The
output is **canonical**: formulas with the same structure give the same
output, whatever tool or author wrote the MathML.

## The result

A conversion returns a **result**: the output, the display flag, where
the output was **taken from** (the converted markup or carried TeX), and
the list of fallbacks.
