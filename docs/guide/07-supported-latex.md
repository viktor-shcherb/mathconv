# Supported LaTeX

Which LaTeX mathconv reads with the `latex` source, how it expands macros from a formula and from a preamble, what it keeps as written, and the fallbacks of LaTeX input.

The `latex` source reads one formula of LaTeX math notation, the
notation that KaTeX, MathJax and LaTeX documents use, and converts it
to every target. LaTeX to LaTeX writes the formula in the
[LaTeX output style](11-latex-style.md), so formulas that differ only
in spelling give the same output. [Concepts](10-concepts.md#latex)
introduces the terms on this page.

```python
import mathconv

mathconv.convert(r"$a \le \frac12$", source="latex")
# 'a \\leq \\frac{1}{2}'
mathconv.convert(r"$a \le \frac12$", source="latex", target="text")
# 'a ≤ 1/2'
```

## Delimiters and display

The input is one formula: a bare body, or a body in its delimiters,
`$…$`, `$$…$$`, `\(…\)` or `\[…\]`. Space before the opening delimiter
is skipped. Text after the closing delimiter is not converted; formulas
in it are counted with the fallback `extra-math`.

The formula is a display formula when its delimiters are `$$…$$` or
`\[…\]`, or when it is a **display environment**: `equation`,
`displaymath`, `align`, `gather`, `multline`, `eqnarray`, `flalign`,
`alignat`, each also starred. A body that begins and ends with one of
these environments makes a display formula whatever delimiters enclose
it. Everything else is inline.

```python
import mathconv

converter = mathconv.Converter(source="latex")
result = converter.result(r"\begin{align} a &= b \\ c &= d \end{align}")
result.output, result.display
# ('\\begin{aligned}a & = b \\\\ c & = d\\end{aligned}', True)
converter.result(r"$\begin{align} a &= b \end{align}$").display
# True
```

## Commands and environments

The reader knows the commands that KaTeX and MathJax share for
mathematics:

- **Symbols**: every command of the symbol table, such as `\alpha`,
  `\leq` and `\rightarrow`, with the synonyms that renderers accept,
  such as `\le` and `\to`, and the macros that MathJax and KaTeX
  define for common sets and HTML entity names, such as `\R` for
  `\mathbb{R}` and `\larr` for `\leftarrow`. The output uses one
  spelling for each symbol.
- **Spacing classes**: a symbol command is spaced by its TeX atom
  class, the class that LaTeX gives it, such as binary operator for
  `\dagger` and relation for `\perp`. Relation characters side by side,
  such as `:=`, `<=` or `=>`, are one relation, as TeX spaces them.
  `\mathrel`, `\mathbin` and the other class commands set the
  spacing of their argument.
- **Fractions and roots**: `\frac`, `\dfrac`, `\tfrac`, `\cfrac`,
  `\binom` and its kin, `\genfrac`, the infix `\over`, `\choose`,
  `\atop` and `\above`, `\sqrt` with its optional index, and
  `\root … \of …`.
- **Scripts**: `_`, `^` and primes, written `'` or `’`, which authors
  type for a prime and which is written `'`. Empty groups with scripts before a
  base, as in `{}^{14}_{6}\mathrm{C}`, are the base's left scripts.
  `\limits` and `\nolimits` move the scripts of an operator such as
  `\sum` or `\int` below and above it or beside it.
- **Accents and stacks**: the accents such as `\hat`, `\bar` and
  `\vec` and their wide forms, `\overline`, `\underline`,
  `\overbrace`, `\underbrace`, `\overset`, `\underset`, `\stackrel`,
  and the extensible arrows such as `\xrightarrow`.
- **Brackets**: `\left`, `\middle` and `\right`, and the manual sizes
  `\big` to `\Bigg` with their `l`, `r` and `m` forms. `<` and `>`
  after any of them are angle brackets, as TeX reads them.
- **Function names**: the known function names, such as `\sin` and
  `\lim`, `\operatorname` and `\operatorname*`. An upright name written
  as `\mathrm{name}` stays as written: `\mathrm{sin}` is not turned
  into `\sin`. Through MathML it does become `\sin`: MathML writes
  both as an upright `mi`, and publishers state known names upright
  without function application, so the MathML reader reads an upright
  known name as a [function name](10-concepts.md#function-names),
  except a [unit](10-concepts.md#function-names-that-are-also-units)
  with no sign of use.
- **Letter styles**: `\mathbf`, `\mathit`, `\mathrm`, `\mathsf`,
  `\mathtt`, `\mathbb`, `\mathfrak`, `\mathcal`, `\mathscr`,
  `\boldsymbol` and `\bm`, and the old switches such as `\bf` and
  `\rm`, which style the rest of their group. `\mathcal` is the
  chancery script and `\mathscr` the roundhand script; the two stay
  apart in the LaTeX output and in text, where a roundhand capital is
  followed by the variation selector U+FE01.
- **Text**: `\text`, `\textrm`, `\textbf` and the other text commands,
  `\mbox` and `\hbox`.
- **Space**: `\,`, `\:`, `\;`, `\!`, `\quad`, `\qquad`, `\ `, `~`,
  `\hspace`, `\kern`, `\mkern`, `\hskip`, `\mskip` and the named
  spaces such as `\thinspace`. A backslash before a tab or a line break
  is a control space, the same as `\ `.
- **Other layout**: `\phantom`, `\hphantom`, `\vphantom`, `\smash`
  with its `[t]` and `[b]` options,
  `\boxed`, `\fbox`, `\cancel`, `\bcancel`, `\xcancel`, `\not`,
  `\color`, `\textcolor`, `\displaystyle` and the other math styles,
  `\mathchoice`, `\bmod`, `\pmod`, `\mod`, `\pod` and `\tag`.

The environments are the matrices `matrix`, `pmatrix`, `bmatrix`,
`Bmatrix`, `vmatrix` and `Vmatrix`, `array`, `cases`, and the lines of
equations `aligned`, `gathered`, `split`, `align`, `gather`,
`multline` and `eqnarray`, each starred form included. The plain TeX
tables `\matrix{…}` and `\eqalign{…}` are read too. In a table `&`
separates cells, `\\`, `\cr` and `\newline` end a row, and `\hline`
and `\hdashline` draw lines between rows.
A table of one line is written as that line in every output: a
one-line `align`, `gather` or `aligned` comes out as its equation
([rule M5](11-latex-style.md#m5-a-table-of-one-line-is-not-an-environment)).
A display environment keeps the formula a display formula, a `\tag`
follows the line as `\tag*`, and content that display style sets
larger keeps display style, as `{\displaystyle …}` in an inline formula.

These commands produce nothing: `\label`, `\nonumber`, `\notag`,
`\relax`, `\nobreak`, `\@`, `\xspace`, `\require{…}`, and the size
switches `\tiny` to `\Huge`, which LaTeX ignores in math mode. A
command that takes an argument drops it as well. `\ensuremath` stands
for its argument.

## Macros and preambles

A formula can define macros with `\newcommand`, `\renewcommand`,
`\providecommand`, `\def`, `\gdef`, `\edef`, `\xdef`, `\let` and
`\DeclareMathOperator`. A definition applies from where it is made to
the end of the formula. Macros take up to nine parameters, the first
one optional when the definition gives its default. A macro made with
`\DeclareMathOperator` is written as `\operatorname` of its name, and
with `\DeclareMathOperator*` as an operator that takes limits.
`\providecommand` defines nothing when the name is already a command
or a macro.

The **preamble** option takes the definitions of a document, read once
when the converter is made, and every formula of the converter can use
them. Everything else in the preamble, such as `\usepackage` or text,
is skipped. A formula's own definition of a name comes before the
preamble's.

```python
import mathconv

converter = mathconv.Converter(source="latex", preamble=r"\newcommand{\R}{\mathbb{R}} \DeclareMathOperator{\tr}{tr}")
converter.convert_batch([r"$x \in \R^n$", r"$\tr A$"])
# ['x \\in \\mathbb{R}^n', '\\operatorname{tr} A']
mathconv.convert(r"\newcommand{\abs}[1]{\left|#1\right|} \abs{x}", source="latex")
# '|x|'
```

A definition whose name or body uses `@` as a letter, as the internals
of packages do, such as `\def\prd@parens{…}`, is left out: outside a
package `@` is not a letter, and such a definition does not mean what
it says.

Expansion is limited for each formula: macros nested at most 64 deep,
at most 4,096 expansions and at most 65,536 bytes of macro bodies read.
A macro whose expansion would pass a limit is left out, with the
fallback `macro-limit` naming it, so a macro that expands to itself
ends.

## Kept as written

`\ce{…}` and `\pu{…}`, the chemical formulas and units of the mhchem
package, are kept as written, with their argument, and give no
fallback: KaTeX and MathJax render them with mhchem loaded.

A command or environment that the reader does not know is kept as
written, with its arguments or body, and recorded with the fallback
`unknown-command` or `unknown-environment`, whose detail is its name.
Renderers that know it still draw it. MathML output marks it with
`class="latex"`, from which the MathML reader takes it back:

```html
<mrow class="latex"><mtext>\foo</mtext><mrow><mo stretchy="false">{</mo><mi>x</mi><mo stretchy="false">}</mo></mrow></mrow>
```

```python
import mathconv

result = mathconv.Converter(source="latex").result(r"$\foo{x} + \begin{tikzcd}a\end{tikzcd}$")
result.output, [(fallback.code, fallback.detail) for fallback in result.fallbacks]
# ('\\foo{x} + \\begin{tikzcd}a\\end{tikzcd}', [('unknown-command', '\\foo'), ('unknown-environment', 'tikzcd')])
```

Among the constructs kept this way are `\substack`, the environments
`subarray`, `smallmatrix`, `alignat` and `flalign`, `\nicefrac`,
`\varprojlim` and its kin, and `\verb`.

## Limits

- An input longer than 256 MiB is not converted and gives empty output
  with the fallback `size-limit`. Groups nested deeper than 256 levels
  keep their text, with the fallback `depth-limit`.
- A group that is not closed at the end of the formula is closed there,
  and a closing brace with nothing to close is dropped, each with the
  fallback `unbalanced-group`.
- `\limits` after a function name that takes limits, such as
  `\max\limits_j`, in an inline formula is not kept: the output is
  `\max_j`, which draws the limit beside the name. On other operators,
  such as `\sum\limits`, it is kept.
- `\label` is dropped, so references to it are lost. `\tag` in an
  inline formula is written as text after a `\qquad`.

## Fallbacks

The fallbacks of LaTeX input, besides `extra-math`, `child-count`,
`unmapped-character`, `depth-limit` and `size-limit`, which
[Supported MathML](06-supported-mathml.md#fallbacks) describes:

| Code                  | Meaning                                                   | The output contains |
|-----------------------|-----------------------------------------------------------|---------------------|
| `unknown-command`     | a command the reader does not know; the detail is the command | the command as written, with its arguments |
| `unknown-environment` | an environment the reader does not know; the detail is its name | the environment as written |
| `unbalanced-group`    | a brace without its partner; the detail is the brace       | the group closed at the end, or nothing for a lone `}` |
| `macro-limit`         | a macro whose expansion would pass a limit; the detail is its name | nothing for that macro |

## Coverage

The [coverage tables](https://github.com/viktor-shcherb/mathconv#quality)
in the README give, for LaTeX formulas held out for testing from the
public [mathconv corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus),
the share fully converted, accepted by KaTeX and MathJax, unchanged by
a second conversion, and drawn the same as the input.
