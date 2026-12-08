# MathML output

The rules for the MathML target, which writes a formula as presentation MathML for browsers and for MathML renderers such as MathJax.

The MathML writer produces one `math` element of **presentation
MathML**, the part of MathML that describes how a formula looks. It
targets **MathML Core**, the subset of MathML that Chrome, Edge,
Firefox and Safari implement natively, and it writes each node of the
formula as one element. An `mrow` groups items only where an element
takes a single argument or where a fence needs one, and an attribute
appears only where it says something that the operator dictionary and
the defaults of MathML do not. The MathML target has no options of its
own and writes no XML declaration or namespace prefix; the `math`
element has no namespace attribute, which HTML does not need.

Examples follow the conventions of [LaTeX output style](11-latex-style.md),
except that the inputs are LaTeX and the outputs are shown without the
surrounding `<math>` element unless the rule concerns it. A MathML input
converts the same way as the LaTeX shown.

| Code | Section                 | Covers  |
|------|-------------------------|---------|
| E    | The `math` element      | display mode and the style of the whole formula |
| T    | Tokens                  | identifiers, numbers, operators, text and letter styles |
| S    | Scripts and limits      | scripts, limits and accents |
| F    | Fractions and roots     | `mfrac`, `msqrt` and `mroot` |
| B    | Brackets                | fences and delimiter sizes |
| M    | Matrices and tables     | `mtable`, alignment and labels |
| Y    | Styles and spaces       | math styles, colours, spaces and phantoms |
| R    | Renderers               | constructs outside MathML Core |
| D    | Differences by design   | what reads back as an equivalent formula |

## The `math` element

### E1. A display formula is `display="block"`

A display formula has `display="block"` on its `math` element; an
inline formula has no `display` attribute.

| Input                | Output |
|----------------------|--------|
| `$$x$$`              | `<math display="block"><mi>x</mi></math>` |
| `$x$`                | `<math><mi>x</mi></math>` |

### E2. A style of the whole formula is on `math`

A math style that applies to the whole formula is written as the
`displaystyle` and `scriptlevel` attributes of the `math` element
itself, with no `mstyle`. It is left out when it is the formula's own
style, as text style is for an inline formula.

| Input                       | Output |
|-----------------------------|--------|
| `\displaystyle \frac{a}{b}` | `<math displaystyle="true" scriptlevel="0"><mfrac><mi>a</mi><mi>b</mi></mfrac></math>` |
| `{\scriptstyle x}`          | `<math displaystyle="false" scriptlevel="1"><mi>x</mi></math>` |
| `\tfrac{1}{2}`              | `<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math>` |

## Tokens

### T1. Identifiers, numbers and operators

A letter or a name is an `mi`, a number an `mn` that holds its decimal
point, and an operator an `mo`. A minus sign is U+2212. Relation
characters in a row are one operator, as TeX sets them.

| Input           | Output |
|-----------------|--------|
| `x + 1`         | `<mi>x</mi><mo>+</mo><mn>1</mn>` |
| `2.5x`          | `<mn>2.5</mn><mi>x</mi>` |
| `-x`            | `<mo>−</mo><mi>x</mi>` |
| `a := b`        | `<mi>a</mi><mo>:=</mo><mi>b</mi>` |
| `\alpha \leq \beta` | `<mi>α</mi><mo>≤</mo><mi>β</mi>` |

### T2. A function name is followed by function application

A function name such as `sin`, or one made with `\operatorname`, is an
`mi` followed by the invisible operator function application, U+2061,
which tells readers and screen readers that the name applies to what
follows. A name with limits keeps it after its scripts. `lim sup` and
`lim inf` hold the thin space, U+2009, that TeX sets between their
words.

| Input                  | Output |
|------------------------|--------|
| `\sin x`               | `<mi>sin</mi><mo>⁡</mo><mi>x</mi>` |
| `\operatorname{sgn} x` | `<mi>sgn</mi><mo>⁡</mo><mi>x</mi>` |
| `\lim_{x \to 0} f`     | `<msub><mi>lim</mi><mrow><mi>x</mi><mo stretchy="false">→</mo><mn>0</mn></mrow></msub><mo>⁡</mo><mi>f</mi>` |
| `\limsup a`            | `<mi>lim sup</mi><mo>⁡</mo><mi>a</mi>` |

### T3. A styled letter is its Unicode character

A letter in a style other than italic is written as the Unicode
character with that style built in, from the Mathematical
Alphanumeric Symbols block, so that it needs no `mathvariant`. An
upright single letter, which `mi` would set in italics, states
`mathvariant="normal"`; a name of several letters is upright by
default and states nothing.

| Input                      | Output |
|----------------------------|--------|
| `\mathbf{v} + \mathcal{F}` | `<mi>𝐯</mi><mo>+</mo><mi>ℱ</mi>` |
| `\mathbb{R}^n`             | `<msup><mi>ℝ</mi><mi>n</mi></msup>` |
| `\mathbf{GL}_2`            | `<msub><mi>𝐆𝐋</mi><mn>2</mn></msub>` |
| `\mathrm{d}x`              | `<mi mathvariant="normal">d</mi><mi>x</mi>` |
| `\mathrm{GL}_n`            | `<msub><mi>GL</mi><mi>n</mi></msub>` |

### T4. Text is `mtext`

Text is an `mtext` that keeps one space at each end, as in LaTeX rule
[T2](11-latex-style.md#t2-text-keeps-one-space-at-each-end). Text of
one punctuation mark, Greek letter or named symbol states
`mathvariant="normal"`, because a reader takes such an `mtext` alone
for math.

| Input              | Output |
|--------------------|--------|
| `\text{if } x > 0` | `<mtext>if </mtext><mi>x</mi><mo>&gt;</mo><mn>0</mn>` |
| `\text{.}`         | `<mtext mathvariant="normal">.</mtext>` |

### T5. An operator states only what differs from the dictionary

The **operator dictionary** of MathML gives each operator character its
form, spacing and stretching. An `mo` has attributes only where the
formula sets it otherwise: an arrow that TeX does not stretch states
`stretchy="false"`, and an operator that LaTeX classes differently
states its form and spacing.

| Input              | Output |
|--------------------|--------|
| `\to`              | `<mo stretchy="false">→</mo>` |
| `x \mathbin{\#} y` | `<mi>x</mi><mo form="infix" lspace="0.222em" rspace="0.222em">#</mo><mi>y</mi>` |

## Scripts and limits

### S1. Scripts are `msub`, `msup` and `msubsup`

A base with scripts is `msub`, `msup` or `msubsup`, and a script on the
left uses `mmultiscripts` with `mprescripts`. A large operator with
limits is the same element: MathML Core sets its scripts above and
below in display style, through the operator's `movablelimits`
property. A prime is `′` in a superscript.

| Input              | Output |
|--------------------|--------|
| `x^2_i`            | `<msubsup><mi>x</mi><mi>i</mi><mn>2</mn></msubsup>` |
| `\sum_{i=1}^n a_i` | `<msubsup><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></msubsup><msub><mi>a</mi><mi>i</mi></msub>` |
| `{}^{14}C`         | `<mmultiscripts><mi>C</mi><mrow/><mrow/><mprescripts/><mrow/><mn>14</mn></mmultiscripts>` |
| `x^{\prime}`       | `<msup><mi>x</mi><mo>′</mo></msup>` |
| `45^\circ`         | `<msup><mn>45</mn><mo>∘</mo></msup>` |

### S2. Accents and items set above or below are `mover` and `munder`

An accent is an `mover` or `munder` whose mark is a postfix `mo` that
states whether it stretches. Anything else set above or below, such as
a horizontal brace or a label over a relation, is the same element
with an ordinary item.

| Input                   | Output |
|-------------------------|--------|
| `\hat{x} + \widehat{xy}` | `<mover><mi>x</mi><mo form="postfix" stretchy="false">^</mo></mover><mo>+</mo><mover><mrow><mi>x</mi><mi>y</mi></mrow><mo form="postfix" stretchy="true">^</mo></mover>` |
| `\overline{AB}`         | `<mover><mrow><mi>A</mi><mi>B</mi></mrow><mo form="postfix" stretchy="true">¯</mo></mover>` |
| `\underbrace{a+b}_{n}`  | `<munder><munder><mrow><mi>a</mi><mo>+</mo><mi>b</mi></mrow><mo>⏟</mo></munder><mi>n</mi></munder>` |
| `\overset{!}{=}`        | `<mover><mo>=</mo><mo>!</mo></mover>` |

## Fractions and roots

### F1. Fractions are `mfrac`, roots `msqrt` and `mroot`

A fraction is an `mfrac`; one without a line states
`linethickness="0"`, inside its parentheses for a binomial
coefficient. A square root is `msqrt` and any other root `mroot`, with
the index second.

| Input                   | Output |
|-------------------------|--------|
| `\frac{a}{b}`           | `<mfrac><mi>a</mi><mi>b</mi></mfrac>` |
| `\binom{n}{k}`          | `<mrow><mo>(</mo><mfrac linethickness="0"><mi>n</mi><mi>k</mi></mfrac><mo>)</mo></mrow>` |
| `\sqrt{x} + \sqrt[3]{y}` | `<msqrt><mi>x</mi></msqrt><mo>+</mo><mroot><mi>y</mi><mn>3</mn></mroot>` |

## Brackets

### B1. A fence is an `mrow` with its delimiters

A pair of delimiters and what they enclose is an `mrow` whose first and
last children are the delimiters. Delimiters that stretch, as from
`\left` and `\right`, state nothing, since the dictionary makes them
stretchy; brackets that TeX keeps at their size state
`stretchy="false"`. A missing side is an empty `mo`.

| Input                       | Output |
|-----------------------------|--------|
| `\left( \frac{a}{b} \right)` | `<mrow><mo>(</mo><mfrac><mi>a</mi><mi>b</mi></mfrac><mo>)</mo></mrow>` |
| `(a, b]`                    | `<mrow><mo stretchy="false">(</mo><mrow><mi>a</mi><mo>,</mo><mi>b</mi></mrow><mo stretchy="false">]</mo></mrow>` |
| `f(x)`                      | `<mi>f</mi><mrow><mo stretchy="false">(</mo><mi>x</mi><mo stretchy="false">)</mo></mrow>` |

### B2. A delimiter of a fixed size states it

A delimiter that `\bigl` and its relatives size states the size as
`minsize` and `maxsize`.

| Input              | Output |
|--------------------|--------|
| `\bigl( x \bigr)`  | `<mrow><mo minsize="1.2em" maxsize="1.2em">(</mo><mi>x</mi><mo minsize="1.2em" maxsize="1.2em">)</mo></mrow>` |

## Matrices and tables

### M1. A table is `mtable`, inside its fence

A matrix, a case analysis or an aligned group of equations is an
`mtable` of `mtr` rows and `mtd` cells. A matrix's brackets are the
fence around it. The table states `displaystyle`, which LaTeX
environments set differently.

| Input                                         | Output |
|-----------------------------------------------|--------|
| `\begin{pmatrix} a & b \\ c & d \end{pmatrix}` | `<mrow><mo>(</mo><mtable displaystyle="false"><mtr><mtd><mi>a</mi></mtd><mtd><mi>b</mi></mtd></mtr><mtr><mtd><mi>c</mi></mtd><mtd><mi>d</mi></mtd></mtr></mtable><mo>)</mo></mrow>` |

### M2. Alignment is stated twice

A column aligned to the left or right states it in `columnalign` on the
`mtable`, which MathML 3 renderers read, and in a `text-align` style
on each of its cells with the `-webkit-left` or `-webkit-right` value,
which Chrome reads. Centred columns state nothing.

| Input                                           | Output |
|-------------------------------------------------|--------|
| `\begin{aligned} x &= 1 \\ y &= 2 \end{aligned}` | `<mtable displaystyle="true" columnalign="right left"><mtr><mtd style="text-align: -webkit-right"><mi>x</mi></mtd><mtd style="text-align: -webkit-left"><mo>=</mo><mn>1</mn></mtd></mtr><mtr><mtd style="text-align: -webkit-right"><mi>y</mi></mtd><mtd style="text-align: -webkit-left"><mo>=</mo><mn>2</mn></mtd></mtr></mtable>` |

### M3. An equation label is a last cell

An equation label is an extra last cell with
`intent=":equation-label"`, so that browsers draw it right of its
equation and assistive technology can tell it from the equation. A row
without a label, or with one that shows nothing but space, has no such
cell.

| Input                                        | Output |
|----------------------------------------------|--------|
| `\begin{align} a &= b \tag{1} \end{align}`   | `<math display="block"><mtable displaystyle="true" columnalign="right left"><mtr><mtd style="text-align: -webkit-right"><mi>a</mi></mtd><mtd style="text-align: -webkit-left"><mo>=</mo><mi>b</mi></mtd><mtd intent=":equation-label"><mtext>(1)</mtext></mtd></mtr></mtable></math>` |

## Styles and spaces

### Y1. A style or a colour inside the formula is `mstyle`

A math style that applies to part of a formula is an `mstyle` with
`displaystyle` and `scriptlevel`, and a colour is an `mstyle` with
`mathcolor`.

| Input                  | Output |
|------------------------|--------|
| `\textcolor{red}{x}`   | `<mstyle mathcolor="red"><mi>x</mi></mstyle>` |

### Y2. Spaces are `mspace`, phantoms `mphantom`

A space is an `mspace` whose width is in ems, three digits after the
point at most. A phantom is an `mphantom`.

| Input              | Output |
|--------------------|--------|
| `a \quad b \, c`   | `<mi>a</mi><mspace width="1em"/><mi>b</mi><mspace width="0.167em"/><mi>c</mi>` |
| `\phantom{x}`      | `<mphantom><mi>x</mi></mphantom>` |

## Renderers

### R1. Constructs outside MathML Core

Three constructs that the writer uses have no MathML Core equivalent.
MathML 3 renderers, which implement the full MathML 3 recommendation,
draw them; a MathML Core renderer draws the content without them.

| Construct | From | MathML 3 renderers (MathJax) | MathML Core (Chrome, Edge) |
|-----------|------|------------------------------|----------------------------|
| `columnlines`, `rowlines` on `mtable` | `array` with vertical rules or `\hline` | lines between columns and rows | no lines |
| `menclose` | `\boxed`, `\cancel`, `\bcancel`, `\xcancel` | the box or the strike | the content alone |
| `mathvariant` other than `normal` | styled text, and characters with no styled code point | the style | upright and plain |

Letters with a styled code point are written as that character (rule
T3), so a style is lost in MathML Core only on text and on characters
such as digits in fraktur. The project checks the output in Chrome
and MathJax; Firefox and Safari are not covered by its checks.

| Input              | Output |
|--------------------|--------|
| `\boxed{x}`        | `<menclose notation="box"><mi>x</mi></menclose>` |
| `\cancel{x}`       | `<menclose notation="updiagonalstrike"><mi>x</mi></menclose>` |

## Differences by design

### D1. What reads back as an equivalent formula

MathML output converted again from MathML to itself comes out
unchanged for almost all formulas; the [README](https://github.com/viktor-shcherb/mathconv#mathml-output)
gives the share. Where it does not, the second output is the same
formula written in its normal form, because the MathML reader
interprets the markup in these ways:

- an upright `mi` that holds a known function name, such as
  `<mi>deg</mi>` from `\mathrm{deg}`, is read as a function name and
  gains function application;
- the italic partial differential `𝜕` is read as `∂`;
- relation characters in separate operators, such as
  `<mo>:</mo><mo>=</mo>`, are read as one relation, `<mo>:=</mo>`;
- a colour that is not a CSS colour name or a hexadecimal colour, as
  LaTeX colour expressions such as `red!50` are, is dropped, and so are
  attributes that state a default, such as `accentunder="false"`;
- brackets that do not pair, or nest more than 16 deep, pair as far as
  the reader can match them;
- combining accents beyond the fixed number that the readers set over
  one letter stay in the letter's text.

[Testing](../internals/03-testing.md) lists every kind of output that
does not convert to itself, including those that are defects to be
removed.
