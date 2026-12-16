# Supported text

Which plain-text math mathconv reads with the `text` source, how spaces and letters are read, and what does not read back as it was written.

The `text` source reads one formula of math typed as plain text, and
everything the [text output](13-text-output.md) writes. Text to text
writes the formula in the text output's own spelling, so formulas that
differ only in spacing give the same output.

```python
import mathconv

mathconv.convert("x^2 + sqrt(a/b) <= (n, k)", source="text", target="latex")
# 'x^2 + \\sqrt{\\frac{a}{b}} \\leq (n, k)'
```

## Numbers, letters and names

| Input | Reads as |
|-------|----------|
| `1,000`, `3.14` | one number: a `.` or `,` between digits joins them |
| `1, 000` | the number 1, a comma and the number 000 |
| `xy` | two identifiers, `x` and `y` |
| `sin x`, `log x`, `max f` | a known function name applied to what follows |
| `lim sup a_n`, `arg min f` | a name of two words; it needs its space |
| `limsup` | six letters: a two-word name typed as one word is letters |
| `2sin x` | 2 and the function `sin`: letters after a digit that spell a name are that name |
| `é`, `e` with a combining accent | a precomposed letter stays one letter; a combining mark is an accent |

## Spaces

Spaces are read only where the text output uses them to tell two
readings apart:

- `a/b` is a fraction and `a / b` the slash operator.
- `1,000` is a number and `1, 000` is not.
- A space separates a function name from the letters after it.

Elsewhere a space reads as nothing: `a+b` and `a + b` are the same
formula, and both come back as `a + b`.

## Operators

These typed pairs read as one relation or operator:

| Pair | `<=` | `>=` | `!=` | `->` | `<-` | `<->` | `=>` | `+-` |
|------|------|------|------|------|------|-------|------|------|
| Reads as | `≤` | `≥` | `≠` | `→` | `←` | `↔` | `⇒` | `±` |

The text output never lets two characters form a pair by accident: the
relations `<` and `=` written one after the other come out as `x < = y`.

A top-level `;` is punctuation.

## Scripts

| Input | Reads as |
|-------|----------|
| `x^2`, `x_i` | `^` and `_` take one item: a letter, a number or a name applied to its arguments |
| `x^(n+1)` | a script in parentheses, which are dropped |
| `10^-5` | a script number may carry its sign |
| `x_i^2` | a subscript and a superscript |
| `f'`, `f''` | primes |
| `90°` | the degree sign as a superscript |
| `x²`, `y₁₂` | superscript and subscript characters as scripts |
| `_6^14 C` | scripts before a space go on the left of the next item |

A `^` or `_` that no item follows reads as the character itself. A `√`
is a symbol; roots are `sqrt(x)` and `root(n, x)`.

## Fractions, names and brackets

| Input | Reads as |
|-------|----------|
| `(a + b)/(c - d)` | a fraction; the parentheses of its parts are dropped |
| `binom(n, k)`, `stack(a, b)` | a binomial and a stacked fraction |
| `sqrt(x)`, `root(3, x)` | a square root and a root of index 3 |
| `hat(x)`, `box(x)` | an accent or an enclosure; `hat` without `(` is three letters |
| `(a, b)`, `[0, 1)`, `{x}` | brackets that pair are a fence |
| `(a, b; c, d)` | a `;` inside brackets separates matrix rows |
| `{x, x > 0; -x, x < 0` | an unclosed `{` with rows is cases |

## What does not read back as written

Some formulas come back as a different formula, or with different
spacing, after a pass through text:

- **Spacing beside operators.** The text output writes its own spacing;
  the spacing of the source is not kept.
- **Separate letters that spell a name.** Letters such as `s`, `i`, `n`
  written one after the other read back as the function `sin` when they
  stand alone or after a digit.
- **Text content that spells math syntax.** Text inside a formula is
  written as it stands, so text that holds `^`, `_{`, `/` or brackets
  reads back as the math it spells.
- **Brackets that do not pair**, and vertical bars, which pair by their
  context.
- **A large operator set as an ordinary symbol**, such as `∑` with
  scripts, which reads back as an operator with limits.
