# Text style

The text writer writes a formula as readable plain Unicode text on one
line. It keeps the structure of the formula with marks that people
commonly type: `^`, `_`, `/` and parentheses, and a few names such as
`sqrt`. A plain reading of the text always means the same formula as
the input. The text writer has no options and no delimiters.

Examples follow the conventions of [LaTeX style](04-latex-style.md).
A **simple** item is a single token or a fence: `x`, `10`, `α`,
`(a + b)`. Any other item is **compound**.

| Code | Group                      | Decides |
|------|----------------------------|---------|
| C    | Characters and spacing     | characters, text and spaces |
| L    | Letters                    | letter styles |
| S    | Scripts                    | `^`, `_` and parentheses around scripts |
| F    | Fractions and roots        | `/`, `binom`, `sqrt` and `root` |
| U    | Under and over             | limits, accents and other items below or above |
| B    | Brackets                   | fences |
| M    | Matrices and tables        | rows and cells |
| E    | Enclosures                 | boxes, strikes and lines |
| P    | Phantoms and other content | phantoms and unknown content |

## Characters and spacing

### C1. Tokens, text and spaces

Characters of tokens and text are written as they are. Operators are
spaced as in LaTeX rule [S2](04-latex-style.md#s2-operators-are-spaced-as-the-operator-dictionary-spaces-them). Inside scripts, limits and indices, no operator
gets spaces. A function name is followed by a space before an
identifier or a number. Text keeps its whitespace as in LaTeX rule [T2](04-latex-style.md#t2-whitespace-in-text-follows-mathml). A
`Space` at least as wide as `\;` is written as one space. There is
never more than one space in a row, and none at the start or end.

| Input                                                          | Output      |
|----------------------------------------------------------------|-------------|
| `<mi>a</mi><mo>+</mo><mi>b</mi><mo>=</mo><mi>c</mi>`           | `a + b = c` |
| `<mi>sin</mi><mo>&#x2061;</mo><mi>x</mi>`                      | `sin x`     |
| `<mi>x</mi><mtext>&#xA0;if&#xA0;</mtext><mi>y</mi>`            | `x if y`    |

## Letters

### L1. Variants become styled letters

A letter in a variant other than normal or italic is written as the
Unicode letter with that style built in, when Unicode has one.
Otherwise the plain letter is written.

| Input                                     | Output |
|-------------------------------------------|--------|
| `<mi mathvariant="double-struck">R</mi>`  | `ℝ`    |
| `<mi mathvariant="bold">x</mi>`           | `𝐱`    |

## Scripts

### S1. Scripts use `^` and `_`

A subscript is written after `_` and a superscript after `^`, the
subscript first. A compound script is put in parentheses. A compound
base is put in parentheses. Primes are apostrophes, as in LaTeX rule [C6](04-latex-style.md#c6-primes-are-apostrophes).
Left scripts are written before the base, followed by a space.

| Input                                                                               | Output     |
|-------------------------------------------------------------------------------------|------------|
| `<msup><mi>x</mi><mn>2</mn></msup>`                                                 | `x^2`      |
| `<msubsup><mi>a</mi><mi>i</mi><mn>2</mn></msubsup>`                                 | `a_i^2`    |
| `<msup><mi>x</mi><mrow><mi>n</mi><mo>+</mo><mn>1</mn></mrow></msup>`                | `x^(n+1)`  |
| `<msup><mrow><mi>a</mi><mi>b</mi></mrow><mn>2</mn></msup>`                          | `(ab)^2`   |
| `<msup><mi>f</mi><mo>′</mo></msup>`                                                 | `f'`       |
| `<mmultiscripts><mi>C</mi><mprescripts/><mn>6</mn><mn>14</mn></mmultiscripts>`      | `_6^14 C`  |

## Fractions and roots

### F1. Fractions use `/`

A fraction is written as numerator, `/` and denominator. A compound
numerator or denominator is put in parentheses. A fraction that stands
directly next to an item other than an operator is itself put in
parentheses.

A fraction without a line is written `binom(n, k)` when it is alone
inside round parentheses, which are then not written, and
`stack(n, k)` otherwise.

| Input                                                                                     | Output        |
|-------------------------------------------------------------------------------------------|---------------|
| `<mfrac><mi>a</mi><mi>b</mi></mfrac>`                                                     | `a/b`         |
| `<mfrac><mrow><mi>a</mi><mo>+</mo><mi>b</mi></mrow><mn>2</mn></mfrac>`                    | `(a + b)/2`   |
| `<mfrac><mn>1</mn><mn>2</mn></mfrac><mi>x</mi>`                                           | `(1/2)x`      |
| `<mo>(</mo><mfrac linethickness="0"><mi>n</mi><mi>k</mi></mfrac><mo>)</mo>`               | `binom(n, k)` |

### F2. Roots use `sqrt` and `root`

A square root is written `sqrt(…)`. A root with an index is written
`root(index, radicand)`.

| Input                                       | Output        |
|---------------------------------------------|---------------|
| `<msqrt><mi>x</mi></msqrt>`                 | `sqrt(x)`     |
| `<mroot><mi>x</mi><mn>3</mn></mroot>`       | `root(3, x)`  |

## Under and over

### U1. Under and over

Limits of a large operator or a function name are written as scripts,
by rule S1. An accent is written as a name applied to its base: `hat`,
`tilde`, `bar`, `vec`, `dot`, `ddot`, `check`, `breve`, `acute`,
`grave` above, and `underline` below. A horizontal brace is written
`overbrace(…)` or `underbrace(…)`, with its label as a script. Anything
else is written `over(base, above)`, `under(base, below)` or
`underover(base, below, above)`.

| Input                                                                                      | Output              |
|--------------------------------------------------------------------------------------------|---------------------|
| `<munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover>` | `∑_(i=1)^n`         |
| `<munder><mi>lim</mi><mrow><mi>x</mi><mo>→</mo><mn>0</mn></mrow></munder>`                 | `lim_(x→0)`         |
| `<mover accent="true"><mi>x</mi><mo>^</mo></mover>`                                        | `hat(x)`            |
| `<munder><munder><mrow><mi>a</mi><mi>b</mi></mrow><mo>⏟</mo></munder><mi>n</mi></munder>`  | `underbrace(ab)_n`  |
| `<mover><mi>x</mi><mo>*</mo></mover>`                                                      | `over(x, *)`        |

## Brackets

### B1. Fences are written with their delimiters

A fence is written as its opening delimiter, its content and its
closing delimiter. A missing delimiter is not written.

```
input:  <mo>|</mo><mi>x</mi><mo>|</mo>
output: |x|
```

## Matrices and tables

### M1. Tables are written in rows

A matrix is written in square brackets, with `, ` between cells and
`; ` between rows. A matrix alone inside a fence uses the fence's
delimiters in place of the square brackets. A table of equations is
written row by row, each row's cells joined as one row of items, with
`; ` between rows.

| Table                                         | Output                |
|-----------------------------------------------|-----------------------|
| rows 1 0 and 0 1, no fence                    | `[1, 0; 0, 1]`        |
| the same matrix inside round parentheses      | `(1, 0; 0, 1)`        |
| equations `a = b` and `c = d`, aligned at `=` | `a = b; c = d`        |

## Enclosures

### E1. Enclosures use names

A box, rounded box or circle is written `box(…)`. Any strike is
written `cancel(…)`. A line on top is `overline(…)`, a line at the
bottom `underline(…)`, and a radical `sqrt(…)`. Content with any other
notation is written alone.

| Input                                                       | Output     |
|-------------------------------------------------------------|------------|
| `<menclose notation="box"><mi>x</mi></menclose>`            | `box(x)`   |

## Phantoms and other content

### P1. Phantoms, verbatim and unknown content

Hidden content is not written; shown phantom content is. A `Verbatim`
node is written as its head followed by each argument in its recorded
brackets. An `Unknown` node is written like a row of its children.

| Input                                          | Output |
|------------------------------------------------|--------|
| `<mi>a</mi><mphantom><mi>x</mi></mphantom>`    | `a`    |
