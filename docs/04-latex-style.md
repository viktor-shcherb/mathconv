# LaTeX style

**The output reads like LaTeX a careful person would write by hand.**
A form that people commonly write is chosen over a form that is only
more uniform, as long as one input always gives one output. When two
rules seem to conflict, this principle decides.

The LaTeX writer turns every math tree into LaTeX by the rules below.
Each rule decides one question; together they make the output
canonical.

Every rule has an example. Inputs are MathML with the surrounding
`<math>` element left out, except where the rule is about that
element. Outputs are the body, without delimiters, except where the
rule is about delimiters.

| Code | Group                 | Decides |
|------|-----------------------|---------|
| C    | Characters            | the command for each character |
| S    | Spacing               | spaces in the LaTeX source and spacing commands |
| G    | Groups and scripts    | braces, and the order of scripts |
| L    | Letters and names     | letter styles, identifiers and function names |
| F    | Fractions and roots   | `\frac`, `\binom`, `\sqrt` |
| U    | Under and over        | limits, accents, braces and arrows set below or above |
| B    | Brackets              | fences, `\left` and `\right`, vertical bars |
| T    | Text                  | `\text` and its contents |
| M    | Matrices and tables   | environments, cells and rows |
| E    | Enclosures            | boxes, strikes and lines around content |
| P    | Phantoms and other content | phantoms and unknown content |
| D    | Delimiters            | `$…$` and `\(…\)` around the body |

## Characters

### C1. Each character has one command

A character that LaTeX writes as a command is always written with the
same command, the one in the symbol table. Aliases never appear.
Where several names exist, the table holds the full name.

| Input                | Output        |
|----------------------|---------------|
| `<mo>≤</mo>`         | `\leq`        |
| `<mo>≠</mo>`         | `\neq`        |
| `<mo>→</mo>`         | `\rightarrow` |
| `<mo>…</mo>`         | `\ldots`      |
| `<mo>⋯</mo>`         | `\cdots`      |
| `<mi>ϕ</mi>`         | `\phi`        |
| `<mi>φ</mi>`         | `\varphi`     |

### C2. Characters that need no command are written as themselves

Latin letters, digits and the ASCII symbols that LaTeX treats as
ordinary are written directly.

| Input                                          | Output  |
|------------------------------------------------|---------|
| `<mi>x</mi><mo>+</mo><mn>1</mn>`               | `x + 1` |
| `<mo>(</mo><mi>a</mi><mo>)</mo>`               | `(a)`   |

### C3. Reserved characters are escaped

The characters `#`, `$`, `%`, `&`, `_`, `{` and `}` are written with a
backslash before them. The backslash itself is `\backslash`.

| Input              | Output       |
|--------------------|--------------|
| `<mo>%</mo>`       | `\%`         |
| `<mo>{</mo>`       | `\{`         |
| `<mo>\</mo>`       | `\backslash` |

### C4. A character with no command is written as text

A character with no LaTeX command in math mode is written inside
`\text{}`. The result records the fallback `unmapped-character`.

| Input          | Output      |
|----------------|-------------|
| `<mi>字</mi>`  | `\text{字}` |

### C5. `<` never touches a letter

Whenever `<` would be directly followed by a letter, `/`, `!` or `?`,
a space is written between them. The output then never contains a
sequence that looks like a markup tag.

| Input                                           | Output   |
|-------------------------------------------------|----------|
| `<mrow><mo>&lt;</mo><mi>b</mi></mrow>`          | `< b`    |

### C6. Primes are apostrophes

A prime character (′, ″, ‴) in a superscript, or directly after a
base, is written as apostrophes, one per prime. `\prime` never
appears.

| Input                                     | Output |
|-------------------------------------------|--------|
| `<msup><mi>f</mi><mo>′</mo></msup>`       | `f'`   |
| `<msup><mi>f</mi><mo>″</mo></msup>`       | `f''`  |
| `<mi>f</mi><mo>′</mo>`                    | `f'`   |

### C7. Thousands separators in numbers are braced

A comma inside a number is written `{,}`, which keeps LaTeX from
adding space after it. A space inside a number is written `\,`.

| Input                  | Output       |
|------------------------|--------------|
| `<mn>1,000</mn>`       | `1{,}000`    |
| `<mn>1 000</mn>`       | `1\,000`     |
| `<mn>3.14</mn>`        | `3.14`       |

## Spacing

### S1. A space separates a name from a following letter or digit

A control word that is directly followed by a letter or a digit gets
one space after it. So does a function name written with
`\operatorname`. In every other position they get none.

| Input                                                     | Output                  |
|-----------------------------------------------------------|-------------------------|
| `<mi>α</mi><mi>x</mi>`                                    | `\alpha x`              |
| `<mi>α</mi><mn>2</mn>`                                    | `\alpha 2`              |
| `<msup><mi>α</mi><mn>2</mn></msup>`                       | `\alpha^2`              |
| `<mi>sgn</mi><mo>&#x2061;</mo><mi>x</mi>`                 | `\operatorname{sgn} x`  |

### S2. Operators are spaced as the operator dictionary spaces them

An operator gets one space on each side where the operator dictionary
gives it space in its form. In practice:

- relations and binary operators in infix form get a space on both
  sides: `a = b`, `a + b`;
- commas and semicolons get a space after them only: `f(x, y)`;
- prefix and postfix operators get none: `-x`, `n!`;
- brackets get none: `(a)`;
- inside a script, a limit or a root index, operators written as one
  character get no spaces, and operators written as commands keep
  them: `x^{n+1}`, `\sum_{i=1}^n`, `\lim_{x \rightarrow 0}`.

| Input                                                           | Output     |
|-----------------------------------------------------------------|------------|
| `<mi>a</mi><mo>+</mo><mi>b</mi><mo>=</mo><mi>c</mi>`            | `a + b = c` |
| `<mo>-</mo><mi>x</mi>`                                          | `-x`       |
| `<mi>f</mi><mo>(</mo><mi>x</mi><mo>,</mo><mi>y</mi><mo>)</mo>`  | `f(x, y)`  |
| `<msup><mi>x</mi><mrow><mi>n</mi><mo>+</mo><mn>1</mn></mrow></msup>` | `x^{n+1}` |

Explicit `lspace` and `rspace` attributes do not change this.

### S3. No space at the edge of a group

A space is written only between two items. The output never has a
space after `{`, before `}`, at its start or at its end. There is
never more than one space in a row outside text.

| Input                                                          | Output       |
|----------------------------------------------------------------|--------------|
| `<msup><mi>x</mi><mrow><mo>-</mo><mn>1</mn></mrow></msup>`     | `x^{-1}`     |

### S4. Space uses the nearest named command

A space is written as the named spacing command whose width is
closest to it. A space narrower than one eighteenth of an em in either
direction is not written.

| Command   | Width in eighteenths of an em |
|-----------|-------------------------------|
| `\!`      | −3                            |
| `\,`      | 3                             |
| `\:`      | 4                             |
| `\;`      | 5                             |
| `\quad`   | 18                            |
| `\qquad`  | 36                            |

A space wider than `\qquad` is written as `\qquad` followed by the
rest, by the same rule.

| Input                          | Output   |
|--------------------------------|----------|
| `<mspace width="0.2em"/>`      | `\,`     |
| `<mspace width="1em"/>`        | `\quad`  |
| `<mo>&#x2009;</mo>`            | `\,`     |

### S5. Line breaks are not written

A line break is dropped. Breaking lines is left to whatever shows the
formula.

| Input                                                               | Output  |
|---------------------------------------------------------------------|---------|
| `<mi>a</mi><mspace linebreak="newline"/><mi>b</mi>`                 | `ab`    |

## Groups and scripts

### G1. A script of one letter or one digit has no braces

A subscript or superscript that is exactly one Latin letter or one
digit is written without braces. Every other script is braced,
including a single command or a number of several digits.

| Input                                                          | Output         |
|----------------------------------------------------------------|----------------|
| `<msup><mi>x</mi><mn>2</mn></msup>`                            | `x^2`          |
| `<msub><mi>a</mi><mi>i</mi></msub>`                            | `a_i`          |
| `<msup><mi>x</mi><mn>10</mn></msup>`                           | `x^{10}`       |
| `<msup><mi>x</mi><mi>α</mi></msup>`                            | `x^{\alpha}`   |
| `<msup><mi>e</mi><mrow><mo>-</mo><mi>x</mi></mrow></msup>`     | `e^{-x}`       |

### G2. Command arguments are always braced

Arguments of commands such as `\frac`, `\sqrt` and `\binom` are always
in braces, even when they are one character.

| Input                                                     | Output         |
|-----------------------------------------------------------|----------------|
| `<mfrac><mn>1</mn><mn>2</mn></mfrac>`                     | `\frac{1}{2}`  |
| `<msqrt><mi>x</mi></msqrt>`                               | `\sqrt{x}`     |

### G3. The subscript comes before the superscript

| Input                                                     | Output         |
|-----------------------------------------------------------|----------------|
| `<msubsup><mi>x</mi><mn>1</mn><mn>2</mn></msubsup>`       | `x_1^2`        |

### G4. A base is braced unless it is one token or a fence

The base of a script is written as it is when it is a single token or
a `Fence`. Any other base is put in braces.

| Input                                                                      | Output              |
|----------------------------------------------------------------------------|---------------------|
| `<msup><mrow><mo>(</mo><mi>a</mi><mo>)</mo></mrow><mn>2</mn></msup>`       | `(a)^2`             |
| `<msup><mfrac><mi>a</mi><mi>b</mi></mfrac><mn>2</mn></msup>`               | `{\frac{a}{b}}^2`   |
| `<msup><mrow><mi>a</mi><mi>b</mi></mrow><mn>2</mn></msup>`                 | `{ab}^2`            |

### G5. An empty script is left out

A script position holding nothing is not written. An empty required
argument is written `{}`.

| Input                                                     | Output       |
|-----------------------------------------------------------|--------------|
| `<msubsup><mi>x</mi><mrow/><mn>2</mn></msubsup>`          | `x^2`        |
| `<mfrac><mi>a</mi><mrow/></mfrac>`                        | `\frac{a}{}` |

### G6. Scripts on the left use an empty base

Left scripts from `mmultiscripts` are written on an empty group in
front of the base.

| Input                                                                                     | Output              |
|-------------------------------------------------------------------------------------------|---------------------|
| `<mmultiscripts><mi>C</mi><mprescripts/><mn>6</mn><mn>14</mn></mmultiscripts>`             | `{}_6^{14}C`        |

## Letters and names

### L1. Variants map to fixed commands

| Variant                | Command          | Example output     |
|------------------------|------------------|--------------------|
| italic (one letter)    | none             | `x`                |
| normal                 | `\mathrm`        | `\mathrm{d}`       |
| bold                   | `\mathbf`        | `\mathbf{x}`       |
| bold-italic            | `\boldsymbol`    | `\boldsymbol{x}`   |
| italic (several letters) | `\mathit`      | `\mathit{ab}`      |
| double-struck          | `\mathbb`        | `\mathbb{R}`       |
| script, bold-script    | `\mathcal`       | `\mathcal{L}`      |
| fraktur, bold-fraktur  | `\mathfrak`      | `\mathfrak{g}`     |
| sans-serif (all kinds) | `\mathsf`        | `\mathsf{A}`       |
| monospace              | `\mathtt`        | `\mathtt{x}`       |

A bold Greek letter is written `\boldsymbol{\alpha}`. A digit or a
symbol in normal variant is written without a command.

### L2. One command per token

A variant command wraps exactly one token. Neighbouring tokens with
the same variant each get their own command.

| Input                                                          | Output                    |
|----------------------------------------------------------------|---------------------------|
| `<mi mathvariant="bold">AB</mi>`                               | `\mathbf{AB}`             |
| `<mi mathvariant="bold">A</mi><mi mathvariant="bold">B</mi>`   | `\mathbf{A}\mathbf{B}`    |

### L3. Styled Unicode letters are written as variants

A letter with a built-in style is written as the plain letter in the
variant command.

| Input           | Output        |
|-----------------|---------------|
| `<mi>𝐱</mi>`    | `\mathbf{x}`  |
| `<mi>ℝ</mi>`    | `\mathbb{R}`  |

### L4. Function names use their command, or `\operatorname`

A function name that LaTeX defines as a command (`\sin`, `\log`,
`\lim`, `\max`, `\det` and the others both KaTeX and MathJax know) is
written with that command. Any other function name is written with
`\operatorname`.

| Input                                                     | Output                  |
|-----------------------------------------------------------|-------------------------|
| `<mi>sin</mi><mo>&#x2061;</mo><mi>x</mi>`                 | `\sin x`                |
| `<mi>sgn</mi><mo>&#x2061;</mo><mi>x</mi>`                 | `\operatorname{sgn} x`  |

### L5. Other multi-letter identifiers are upright names

An identifier of several letters that is not a function name is
written with `\mathrm`.

| Input               | Output           |
|---------------------|------------------|
| `<mi>area</mi>`     | `\mathrm{area}`  |

## Fractions and roots

### F1. Fractions use `\frac`

Every fraction with a line is written `\frac`, whatever its style or
the `bevelled` attribute.

| Input                                                 | Output         |
|-------------------------------------------------------|----------------|
| `<mfrac bevelled="true"><mn>1</mn><mn>2</mn></mfrac>` | `\frac{1}{2}`  |

### F2. Fractions without a line

A fraction without a line, alone inside round parentheses, is written
`\binom`. Any other fraction without a line is written with
`\genfrac`.

| Input                                                                                          | Output                         |
|------------------------------------------------------------------------------------------------|--------------------------------|
| `<mrow><mo>(</mo><mfrac linethickness="0"><mi>n</mi><mi>k</mi></mfrac><mo>)</mo></mrow>`        | `\binom{n}{k}`                 |
| `<mfrac linethickness="0"><mi>n</mi><mi>k</mi></mfrac>`                                         | `\genfrac{}{}{0pt}{}{n}{k}`    |

### F3. Roots

| Input                                       | Output          |
|---------------------------------------------|-----------------|
| `<msqrt><mi>x</mi></msqrt>`                 | `\sqrt{x}`      |
| `<mroot><mi>x</mi><mn>3</mn></mroot>`       | `\sqrt[3]{x}`   |

## Under and over

### U1. Large operators and limits

Limits of a large operator, or of a function name such as `lim`, are
written as subscript and superscript. When MathML turns movable limits
off, `\limits` follows the operator.

| Input                                                                                      | Output                        |
|--------------------------------------------------------------------------------------------|-------------------------------|
| `<munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover>` | `\sum_{i=1}^n`                |
| `<munder><mo movablelimits="false">∑</mo><mi>i</mi></munder>`                              | `\sum\limits_i`               |
| `<munder><mi>lim</mi><mrow><mi>x</mi><mo>→</mo><mn>0</mn></mrow></munder>`                 | `\lim_{x \rightarrow 0}`      |
| `<msubsup><mo>∫</mo><mn>0</mn><mn>1</mn></msubsup>`                                        | `\int_0^1`                    |

### U2. Accents

An accent above or below one character uses the narrow accent command.
Above anything wider it uses the wide command.

| Accent | One character | Wider            |
|--------|---------------|------------------|
| ^      | `\hat`        | `\widehat`       |
| ~      | `\tilde`      | `\widetilde`     |
| ¯ ‾    | `\bar`        | `\overline`      |
| →      | `\vec`        | `\overrightarrow`|
| ˙ ¨    | `\dot`, `\ddot` | `\dot`, `\ddot` |
| _ (below) | `\underline` | `\underline`   |

| Input                                                               | Output            |
|---------------------------------------------------------------------|-------------------|
| `<mover accent="true"><mi>x</mi><mo>^</mo></mover>`                 | `\hat{x}`         |
| `<mover accent="true"><mrow><mi>a</mi><mi>b</mi></mrow><mo>^</mo></mover>` | `\widehat{ab}` |

### U3. Braces and arrows over and under

Horizontal braces and stretchy arrows use their own commands. A brace
with a label is written as a script on the brace command. An arrow
with text above or below uses `\xrightarrow` or `\xleftarrow`.

| Input                                                                                      | Output                         |
|--------------------------------------------------------------------------------------------|--------------------------------|
| `<munder><mrow><mi>a</mi><mi>b</mi></mrow><mo>⏟</mo></munder>`                              | `\underbrace{ab}`              |
| `<munder><munder><mrow><mi>a</mi><mi>b</mi></mrow><mo>⏟</mo></munder><mi>n</mi></munder>`  | `\underbrace{ab}_n`            |
| `<mover><mo>→</mo><mi>f</mi></mover>`                                                      | `\xrightarrow{f}`              |

### U4. Anything else set below or above

Any other content below or above a base uses `\underset` and
`\overset`. With both, `\underset` is outside.

| Input                                                                     | Output                            |
|---------------------------------------------------------------------------|-----------------------------------|
| `<mover><mi>x</mi><mo>*</mo></mover>`                                     | `\overset{*}{x}`                  |
| `<munderover><mi>X</mi><mi>a</mi><mi>b</mi></munderover>`                 | `\underset{a}{\overset{b}{X}}`    |

## Brackets

### B1. `\left` and `\right` only around tall content

A stretchy fence is written with `\left` and `\right` when its content
contains a fraction, a root, a table, an under or over construct, or a
large operator. Otherwise its delimiters are written plainly. A fence
that is not stretchy is always written plainly.

| Input                                                                                          | Output                          |
|------------------------------------------------------------------------------------------------|---------------------------------|
| `<mo>(</mo><mi>a</mi><mo>+</mo><mi>b</mi><mo>)</mo>`                                           | `(a + b)`                       |
| `<mo>(</mo><mfrac><mi>a</mi><mi>b</mi></mfrac><mo>)</mo>`                                      | `\left(\frac{a}{b}\right)`      |

### B2. A missing side is written as a dot

When `\left` and `\right` are used and one side has no delimiter, that
side is written `\left.` or `\right.`. Without `\left` and `\right`,
the missing side is not written.

| Input                                                                                          | Output                          |
|------------------------------------------------------------------------------------------------|---------------------------------|
| `<mfenced open="{" close=""><mfrac><mi>a</mi><mi>b</mi></mfrac></mfenced>`                     | `\left\{\frac{a}{b}\right.`     |

### B3. Delimiter commands

- `(` and `)` are written `(` and `)`.
- `[` and `]` are written `[` and `]`.
- `{` and `}` are written `\{` and `\}`.
- `⟨` and `⟩` are written `\langle` and `\rangle`.
- `⌊` and `⌋` are written `\lfloor` and `\rfloor`.
- `⌈` and `⌉` are written `\lceil` and `\rceil`.
- The vertical bar U+007C is written `|`.
- The double vertical bar `‖` is written `\|`.

### B4. A lone vertical bar between items is `\mid`

A vertical bar that has no partner and stands in infix form, as in set
notation, is written `\mid`.

```
input:  <mo>{</mo><mi>x</mi><mo>|</mo><mi>x</mi><mo>&gt;</mo><mn>0</mn><mo>}</mo>
output: \{x \mid x > 0\}
```

## Text

### T1. Text uses `\text`

Text is written in `\text{}`. Bold, italic, sans-serif and monospace
text use `\textbf`, `\textit`, `\textsf` and `\texttt`.

| Input                                         | Output          |
|-----------------------------------------------|-----------------|
| `<mtext>if</mtext>`                           | `\text{if}`     |
| `<mtext mathvariant="bold">Note</mtext>`      | `\textbf{Note}` |

### T2. Whitespace in text follows MathML

Whitespace at the start and end of a token is removed and runs of
whitespace inside it become one space, as MathML specifies. A
no-break space (U+00A0) is kept and written as an ordinary space.

| Input                                     | Output           |
|-------------------------------------------|------------------|
| `<mtext>  for   all </mtext>`             | `\text{for all}` |
| `<mtext>&#xA0;if&#xA0;</mtext>`           | `\text{ if }`    |

### T3. Special characters in text

Inside text, `#`, `$`, `%`, `&`, `_`, `{` and `}` get a backslash.
`\`, `~`, `^`, `<` and `>` are written `\textbackslash`,
`\textasciitilde`, `\textasciicircum`, `\textless` and `\textgreater`.

| Input                       | Output                   |
|-----------------------------|--------------------------|
| `<mtext>50% off</mtext>`    | `\text{50\% off}`        |
| `<mtext>&lt;b&gt;</mtext>`  | `\text{\textless b\textgreater}` |

### T4. String literals keep their quotes

An `ms` is written as text with its quotes, which are `"` unless the
`lquote` and `rquote` attributes say otherwise.

| Input              | Output           |
|--------------------|------------------|
| `<ms>abc</ms>`     | `\text{"abc"}`   |

## Matrices and tables

### M1. The environment follows from role, fences and alignment

| Table                                                    | Environment |
|----------------------------------------------------------|-------------|
| equations, columns aligned right, left, right and so on  | `aligned`   |
| equations, one centred column                            | `gathered`  |
| matrix, alone inside `(` `)`                             | `pmatrix`   |
| matrix, alone inside `[` `]`                             | `bmatrix`   |
| matrix, alone inside `{` `}`                             | `Bmatrix`   |
| matrix, alone inside single vertical bars                | `vmatrix`   |
| matrix, alone inside double vertical bars `‖`            | `Vmatrix`   |
| matrix, after a lone `{`, two columns aligned left       | `cases`     |
| matrix, every column centred, no lines                   | `matrix`    |
| anything else                                            | `array`     |

The first row that fits decides.

```
input:  <mo>(</mo>
        <mtable>
          <mtr><mtd><mn>1</mn></mtd><mtd><mn>0</mn></mtd></mtr>
          <mtr><mtd><mn>0</mn></mtd><mtd><mn>1</mn></mtd></mtr>
        </mtable>
        <mo>)</mo>
output: \begin{pmatrix}1 & 0 \\ 0 & 1\end{pmatrix}
```

### M2. Cells and rows are separated by ` & ` and ` \\ `

Cells are separated by a space, `&` and a space. Rows are separated by
a space, `\\` and a space. There is no `\\` after the last row and no
space next to `\begin{…}` or `\end{…}`. An empty cell is written as
nothing, and the two spaces around it become one.

```
input:  <mtable>
          <mtr><mtd><mi>a</mi></mtd><mtd/></mtr>
          <mtr><mtd><mi>c</mi></mtd><mtd><mi>d</mi></mtd></mtr>
        </mtable>
output: \begin{matrix}a & \\ c & d\end{matrix}
```

### M3. `array` states alignment and lines

An `array` has a column specification of `l`, `c` and `r`, with `|`
between columns that have a line between them. A line between rows is
`\hline` after the row separator.

```
input:  <mtable columnalign="left right" columnlines="solid">
          <mtr><mtd><mi>a</mi></mtd><mtd><mi>b</mi></mtd></mtr>
        </mtable>
output: \begin{array}{l|r}a & b\end{array}
```

## Enclosures

### E1. Notations map to fixed commands

| Notation                         | Command        |
|----------------------------------|----------------|
| `box`, `roundedbox`              | `\boxed`       |
| `updiagonalstrike`               | `\cancel`      |
| `downdiagonalstrike`             | `\bcancel`     |
| both diagonal strikes            | `\xcancel`     |
| `top`                            | `\overline`    |
| `bottom`                         | `\underline`   |
| `radical`                        | `\sqrt`        |

Any other notation is not written; the content is written alone and
the fallback `unsupported-notation` is recorded. Several notations
nest in the order of the table, with the first row outermost.

| Input                                                       | Output           |
|-------------------------------------------------------------|------------------|
| `<menclose notation="box"><mi>x</mi></menclose>`            | `\boxed{x}`      |
| `<menclose notation="circle"><mi>x</mi></menclose>`         | `x`              |

## Phantoms and other content

### P1. Phantoms map to fixed commands

| Phantom                                       | Command      |
|-----------------------------------------------|--------------|
| hidden, all dimensions kept                   | `\phantom`   |
| hidden, only width kept                       | `\hphantom`  |
| hidden, only height and depth kept            | `\vphantom`  |
| shown, height and depth not kept              | `\smash`     |
| shown, all dimensions kept                    | no command   |

Any other combination uses the row of this table that differs in the
fewest dimensions, taking the first such row.

| Input                                         | Output          |
|-----------------------------------------------|-----------------|
| `<mphantom><mi>x</mi></mphantom>`             | `\phantom{x}`   |

### P2. Verbatim LaTeX is written back unchanged

A `Verbatim` node in the `latex` notation is written as its head
followed by each argument in its recorded brackets. The arguments
themselves follow these rules. The head counts as a control word for
rule S1. An environment is written `\begin{name}`, the arguments, the
body and `\end{name}`.

```
tree:   Verbatim, command, head \foo, one argument in braces holding
        the identifier x
output: \foo{x}
```

A `Verbatim` node in another notation is written as its head inside
`\text{}`, followed by each argument in braces.

### P3. Unknown content is written like a row

An `Unknown` node is written like a row of its children. Its loose text
was lowered to one token per character, so it is written by the rules
for tokens.

| Input                                                          | Output   |
|----------------------------------------------------------------|----------|
| `<apply><plus/><ci>a</ci><ci>b</ci></apply>`                   | `ab`     |

## Delimiters

### D1. Delimiters follow the option

The option `delimiters` has three values:

| Value    | Inline formula | Display formula |
|----------|----------------|-----------------|
| `none`   | body alone     | body alone      |
| `dollar` | `$…$`          | `$$…$$`         |
| `paren`  | `\(…\)`        | `\[…\]`         |

There is no space between a delimiter and the body. The default is
`none`.

| Input                                        | `dollar`  | `paren`  |
|----------------------------------------------|-----------|----------|
| `<math><mi>x</mi></math>`                    | `$x$`     | `\(x\)`  |
| `<math display="block"><mi>x</mi></math>`    | `$$x$$`   | `\[x\]`  |

### D2. An empty formula has empty output

A formula with no content gives an empty body. With delimiters, it
still gets its delimiters.

| Input            | Output |
|------------------|--------|
| `<math></math>`  | (empty) |
