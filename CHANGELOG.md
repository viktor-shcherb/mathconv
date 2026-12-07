# Changelog

Release notes for every version of mathconv, newest first. Unreleased
changes are described by the fragments in [`changes/`](changes).

## 0.1.0a5 (2026-12-07)

### Added

- mathconv reads LaTeX: `source="latex"` converts one LaTeX formula, bare or in its delimiters `$…$`, `$$…$$`, `\(…\)` or `\[…\]` or a display environment such as `equation` or `align`, to every target, and LaTeX to LaTeX writes it in the one style of the LaTeX output. It reads the commands and environments that KaTeX and MathJax share and expands the macros that a formula defines with `\newcommand`, `\def`, `\let` or `\DeclareMathOperator`; the new `preamble` option gives a converter the definitions of a whole document. mhchem's `\ce` and `\pu` are kept as written, and so is any command or environment the reader does not know, reported with the new fallbacks `unknown-command` and `unknown-environment`; `unbalanced-group` reports a brace without its partner and `macro-limit` a macro whose expansion passes the limits. [Supported LaTeX](https://mathconv.dev/docs/guide/supported-latex/) lists what is read.
- The Rust crate builds each reader and writer behind a Cargo feature of its own, `read-mathml`, `read-latex`, `write-latex` and `write-text`, all enabled by default, so that a program can leave out the formats it does not use. The Python and npm packages ship every format.
- The website has a page for LaTeX to LaTeX and for LaTeX to text, and its playground converts LaTeX input.

### Changed

- In LaTeX output, content that an `mstyle` colours with `mathcolor` or `color` is written with `\textcolor`: `<mstyle mathcolor="blue"><mi>y</mi></mstyle>` gave `y` and now gives `\textcolor{blue}{y}`.
- In LaTeX output of a display formula, scripts that MathML sets beside a sum or another operator with movable limits are written with `\nolimits`, so that LaTeX keeps them beside it, except in the cells of matrices, arrays and cases, which LaTeX sets in text style: `<msub><mo>∑</mo><mi>i</mi></msub>` in a display formula gave `\sum_i` and now gives `\sum\nolimits_i`.
- In LaTeX output, scripts on an empty base keep their empty group, so they stay where the source sets them: `a = {}^1 b` gave `a =^1 b` and now gives `a = {}^{1}b`. Only primes or a degree sign attach to a preceding identifier, number or fence, as in `f'` and `90^{\circ}`.
- In LaTeX output, an operator that is a run of full stops is spaced as a full stop: `<mi>a</mi><mo>...</mo><mi>b</mi>` gave `a ... b` and now gives `a...b`.
- In LaTeX output, the label of a line that follows it after `\qquad` is written as reading the output gives it, without spaces around `\qquad`: `<mtable><mlabeledtr><mtd><mtext>(1)</mtext></mtd><mtd><mi>E</mi><mo>=</mo><mi>m</mi><msup><mi>c</mi><mn>2</mn></msup></mtd></mlabeledtr></mtable>` gave `E = mc^2 \qquad \text{(1)}` and now gives `E = mc^2\qquad\text{(1)}`.
- `lg` is a known function name, which LaTeX output writes as `\lg`: `<mi>lg</mi><mi>x</mi>` gave `\mathrm{lg}x` and now gives `\lg x`.
- In LaTeX output, an operator `mod` is written `\bmod`: `<mi>a</mi><mo>mod</mo><mi>b</mi>` gave `a \mathrm{mod} b` and now gives `a \bmod b`.
- In LaTeX output, an arrow that MathML keeps from stretching takes its label with `\overset`: `<mover><mo stretchy="false">→</mo><mi>f</mi></mover>` gave `\xrightarrow{f}` and now gives `\overset{f}{\to}`.
- In LaTeX output, the spaces around an operator are the ones that reading the output gives it: an operator that is a letter, such as `<mo>Δ</mo>`, stands without spaces, and an identifier that is a relation or a binary operator stands between them: `<mi>N</mi><mo>Δ</mo><mi>E</mi>` gave `N \Delta E` and now gives `N\Delta E`.
- In LaTeX output, a script base written as one command, such as `\underline{x}` or letters in `\mathrm{…}`, takes no braces, and rows of one empty cell at the end of a table are left out. The angle brackets U+2329, U+232A, U+3008 and U+3009 pair as `\langle` and `\rangle` do.
- In LaTeX output, a delimiter of a fixed size, from equal `minsize` and `maxsize` of 1.2 em to 2.5 em, keeps it as `\bigl`, `\Bigr`, `\biggm` and their kin, and a fence with one is not written with `\left` and `\right`: `<mo minsize="1.2em" maxsize="1.2em">(</mo><mi>x</mi><mo minsize="1.2em" maxsize="1.2em">)</mo>` gave `(x)` and now gives `\bigl(x\bigr)`.
- In LaTeX output, a space of 4 eighteenths of an em is written `\:` and the control space `\ ` keeps its own width of a third of an em: `<mspace width="0.222em"/>` gave `\ ` and now gives `\:`.
- In LaTeX output, an operator is spaced by the form its place in the written group gives it, as reading the output gives it, rather than by the form of its markup: `<mi>X</mi><mi>~</mi><mi>F</mi>` gave `X\sim F` and now gives `X \sim F`, and `<mi>a</mi><mo>⋯</mo><mi>b</mi>` gave `a \cdots b` and now gives `a\cdots b`. An operator whose markup sets a form that changes its spacing in TeX keeps it with a class command, as in `a{+}b`.

### Fixed

- LaTeX output writes the fullwidth relations `＜`, `＝` and `＞` and the CJK white square brackets `〚` and `〛` as `<`, `=`, `>`, `⟦` and `⟧`, spaced as those: `<mo>＝</mo>` gave `\text{＝}` with an `unmapped-character` fallback and now gives `=`.
- MathML input reads a script capital followed by variation selector 2, the roundhand script, apart from the chancery script of `\mathcal`: LaTeX output writes it as `\mathscr`, and text output keeps the selector. A script capital alone or with variation selector 1 is still `\mathcal`.
- In LaTeX output, a superscript that starts with primes writes the primes as apostrophes and the rest after `^`, which TeX joins to them: `<msup><mi>f</mi><mrow><mo>′</mo><mn>2</mn></mrow></msup>` gave `f^{'2}`, which TeX sets as a prime raised inside the superscript, and now gives `f'^2`.
- A `*` at the start of a table row in LaTeX output is written `{*}`, so that `\\` does not take it for its star.
- In LaTeX output, a left script directly before a base that starts with a letter or digit is braced, a degree sign as a script base keeps its own group, a point that starts a number stands against its digits, and the divides sign at the start of a row is the bar `|`.

Measured speed, MathML to LaTeX on one core of a GitHub-hosted ubuntu-latest runner (AMD EPYC 7763 64-Core Processor): 576,578 typical formulas a second through `Converter.convert_batch` and 598,090 in the Rust core; over the whole benchmark set, with its large and stress formulas, 230,141 and 235,561. LaTeX to LaTeX: 141,916 and 145,059 typical formulas a second, and 21,822 and 22,640 over the whole set of LaTeX formulas (commit 82b3a5cf5d07, 2026-12-07).

## 0.1.0a4 (2026-12-04)

### Added

- mathconv is on npm as `@mathconv/mathconv`: a WebAssembly build of the same engine, with TypeScript declarations, whose `convert` and `Converter` (`convert`, `result`, `convertBatch` and `resultBatch`) take the options of the Python package and give the same output. It works in Node.js 22.12 and later, Deno 2.9 and later with `--allow-read` for the package's `.wasm` file, bundlers and browsers, as the [JavaScript API reference](https://mathconv.dev/docs/guide/javascript-api/) describes.
- The documentation is a user guide at [mathconv.dev/docs](https://mathconv.dev/docs/): installation, the Python and JavaScript APIs, the options, rendering the LaTeX output with KaTeX, MathJax and LaTeX, supported MathML, performance and a FAQ, with reference pages for the concepts, the LaTeX style rules and the text output. It also notes that MathJax 3 needs its `textmacros` package to show escaped characters in `\text{}` correctly.
- The website [mathconv.dev](https://mathconv.dev/) has a page for each conversion, with examples and the calls in Python and JavaScript, and a benchmarks page, next to the playground and the documentation.

### Performance

- The playground converts typical formulas about 1.7 times as fast: its WebAssembly build, the one the npm package ships, is optimised for speed as well as size, which makes the module about 9% larger.

Measured speed, MathML to LaTeX on one core of a GitHub-hosted ubuntu-latest runner (AMD EPYC 9V74 80-Core Processor): 806,479 typical formulas a second through `Converter.convert_batch` and 847,127 in the Rust core; over the whole benchmark set, with its large and stress formulas, 313,018 and 318,986 (commit 483efea79f45, 2026-12-04).

## 0.1.0a3 (2026-12-04)

### Added

- A security policy, `SECURITY.md`, describes how to report security
  problems privately. Questions go to hello@mathconv.dev, and requests to
  remove corpus formulas to legal@mathconv.dev.
- The website [mathconv.dev](https://mathconv.dev/) has a playground that
  converts MathML in the browser with a WebAssembly build of mathconv,
  renders the result with KaTeX and MathJax, and makes share and
  bug-report links.

### Changed

- A combining mark for symbols, U+20D0 to U+20FF, at the start of text is
  kept, `\text{⃗b}`, instead of left out: KaTeX and MathJax read it there.
- Row labels such as equation numbers are kept instead of left out (#5).
  A display formula that a labelled table makes up gets `\tag*{(1)}` on
  each line, in `align*` or `gather*` when it has several lines; anywhere
  else a label follows its line, after `\qquad` in LaTeX and after a space
  in text. The new MathML option `drop_labels=True` leaves labels out.
- An option value of the wrong type, such as `drop_labels=1`, still raises
  `TypeError`, now with a message that names the option and the type it
  takes.
- A fence delimiter that holds a prime along with other characters, such
  as `close="%′"`, is written as text, like a delimiter that is a prime
  alone: `\text{\%′}` instead of `\%'`.

### Fixed

- A script after or on content that ends in a prime, a degree sign or a
  subscript that is not its own script, such as a fence without a closing
  delimiter or styled text that ends in a prime, makes no double
  superscript or subscript, which LaTeX rejects: `(x_1{}_2` instead of
  `(x_1_2`, and `{\mathrm{a}{}^{\circ}}^2` instead of
  `\mathrm{a}{}^{\circ}^2`.
- A combining mark that KaTeX cannot read where it stands is left out of
  `\text{}` and of identifiers with an `unmapped-character` fallback
  (#4): a mark of U+0300 to U+036F other than the text accents, such as
  the stroke in `<mtext>g&#x336;</mtext>`, which gives `\text{g}` instead
  of `\text{g̶}`, and any mark of that block after a space or an escaped
  character such as `\%`. Text output keeps the mark.

### Performance

- The Python calls read their inputs in place instead of copying them and
  build their results from one buffer: `convert_batch` and `result_batch`
  take about 4% to 8% fewer instructions per formula, and `convert` and
  `result` about 3% to 5% fewer.
- Conversion asks only the rewrite rules that a formula could need, and
  most formulas need none: typical formulas take about 1% to 5% fewer
  instructions, and very large ones about as many as before.

Measured speed, MathML to LaTeX on one core of a GitHub-hosted ubuntu-latest runner (AMD EPYC 9V74 80-Core Processor): 799,951 typical formulas a second through `Converter.convert_batch` and 840,418 in the Rust core; over the whole benchmark set, with its large and stress formulas, 312,739 and 318,945 (commit d915ff645080, 2026-12-04).

## 0.1.0a2 (2026-12-03)

### Changed

- Lines of equations written as three columns, with the relation in a
  column of its own, convert like the same lines in two columns:
  `\begin{aligned}a & = b \\ c & = d\end{aligned}` instead of a `matrix`
  or `array` with `a & = & b`, `cases` after an opening brace, and
  `a = b; c = d` in text instead of `[a, = , b; c, = , d]`. A column of
  left-aligned lines inside brackets is a one-column array,
  `\left[\begin{array}{l}a = 1 \\ b = 2\end{array}\right]`, instead of an
  `aligned` whose lines begin with `&`.
- Letters are written as authors type them: an italic identifier of
  several letters as plain letters, `dt` instead of `\mathit{dt}`; a Greek
  letter in a token of upright Latin letters outside the style command,
  which styles only Latin letters, `50\mu\mathrm{A}` instead of
  `50\mathrm{\mu A}`; and the black-letter ℜ and ℑ as `\Re` and `\Im`
  instead of `\mathfrak{R}` and `\mathfrak{I}`.
- The parallel sign ∥ pairs like the double bar around content, so a norm
  is `\|x\|` instead of `\| x \|`, and between two items it is
  `\parallel`, as in `D(p \parallel q)` instead of `D(p \| q)`.
- The LaTeX has fewer spaces where TeX ignores them, so formulas render as
  before: `a = -\Delta V` instead of `a = - \Delta V`, `(\sum_i a_i`
  instead of `( \sum_i a_i`, `T''` instead of `T ''`, and one space after
  a control space, `a\ = \ b`. A thin space inside a token is `\,` instead
  of `\thinspace`, and text output tightens likewise, `I = ΔQ ∕ Δt`
  instead of `I = Δ Q ∕ Δ t`.

### Fixed

- A colon followed by an equals sign is the operator `:=`, `a := b`
  instead of `a: = b`, and a comma that `mtext` sets between two numbers
  is a digit group separator, `50{,}000` instead of `50, 000` (`50,000` in
  text).
- Primes and degree signs next to a superscript are written so that they
  make no double superscript, which KaTeX and MathJax reject (#3):
  `s^2{}'` instead of `s^2'`, `W{'}_i^{\mu}` instead of `W'_i^{\mu}`,
  `9^{\circ}{}'` instead of `9^{\circ}'`, and `\text{'}s\text{'}^2` for
  apostrophes that delimit a fence. A label beyond a brace over a sum is
  `\overset{2}{\sum^{⏞}}` instead of `\sum^{⏞}^2`, and an apostrophe in a
  superscript is a prime, `x'` instead of `x^{'}`.
- Function names are recognised in more of the forms that markup uses:
  upright letters that spell a name before a bracket or a script,
  `\max(a, b)` instead of `\mathrm{max}(a, b)`; `min` or `max` after
  `arg`, `\arg\min x` instead of `\arg\mathrm{min}x`; and a name with a
  space inside one token, `\limsup_{n \to \infty}` instead of
  `\underset{n \to \infty}{\mathrm{lim\ sup}}`, and
  `\operatorname{arg\,max}` for arg max.
- Fewer characters are kept as text with an `unmapped-character` fallback:
  an accented letter inside a longer identifier is `\mathrm{r\hat{e}t}`
  instead of `\mathrm{r\text{ê}t}`, a code point that the mathematical
  alphanumeric blocks leave unassigned is its letter, U+1D455 as `h`, and
  a space character such as U+2005 inside an identifier is a space
  command, `\mathrm{a\ b}`. On the formulas held out for testing, 99.7%
  now convert without a fallback, up from 99.5%.

### Performance

- Conversion executes about 14% fewer processor instructions than in
  0.1.0a1, as the benchmark gate in continuous integration counts them
  over the benchmark formulas whose output is unchanged.

Measured speed, MathML to LaTeX on one core of a GitHub-hosted ubuntu-latest runner (AMD EPYC 9V74 80-Core Processor): 737,495 typical formulas a second through `Converter.convert_batch` and 829,256 in the Rust core; over the whole benchmark set, with its large and stress formulas, 291,985 and 315,821 (commit f33ec785c69b, 2026-12-03).

## 0.1.0a1 (2026-12-03)

### Added

- mathconv reads presentation MathML of every version, MathML 2, 3 and 4
  and MathML Core, whether it is written as XML with namespace prefixes
  such as `mml:` or embedded in HTML. Broken markup, such as unclosed
  tags, stray closing tags and undefined entities, is repaired rather
  than rejected.
- Content MathML is converted too: arithmetic, functions, relations,
  calculus with bound variables and limits, `piecewise`, intervals, sets,
  vectors and matrices come out in the notation of hand-written
  mathematics, with parentheses only where they are needed, as in
  `(a + b)c` and `\int_0^1 x^2\,dx`.
- The `latex` target writes every formula in one consistent style,
  whichever tool produced the MathML, and the style is chosen from how
  authors write LaTeX by hand. The `text` target writes plain Unicode
  text on one line in the notation people type, such as `sqrt(x^2 + 1)`,
  `a/b` and `binom(n, k)`.
- Scripts, fractions, binomials and roots become `x_i`, `\frac{a}{b}`,
  `\binom{n}{k}` and `\sqrt[3]{x}`; accents, horizontal braces and
  labelled arrows become `\hat{x}`, `\overbrace{a + b}` and
  `\xrightarrow{…}`; and limits are written as authors type them, such as
  `\sum_{i=1}^n` and `\lim_{x \to 0}`.
- Brackets pair into fences whether they are written with `mfenced` or as
  plain characters, including half-open intervals such as `[a, b)`,
  absolute values and set bars such as `\{x \mid x > 0\}`, with `\left`
  and `\right` only around tall content. Tables become `matrix`,
  `pmatrix`, `bmatrix`, `cases` or `array` environments, and systems of
  equations become `aligned` or `gathered`, with column alignment read
  from the markup.
- Each character is written with the command authors use most, such as
  `\leq`, `\to` and `\dots`, and common scientific symbols have fixed
  spellings, such as `30^{\circ}` for 30° and `\mu` for the micro sign.
  Spaces around operators follow the MathML operator dictionary, and
  explicit space becomes the nearest named command, such as `\,`, `\;`
  or `\quad`.
- Function names such as `sin` and `log` are recognised, also when the
  markup spells them letter by letter before a function application, and
  are written `\sin`, `\log` or `\operatorname{sgn}`, while the `min` of
  `5 min` stays a unit. Letter styles apply to whole runs of letters, as
  in `\mathbf{v}` and `\mathrm{KCl}_2`.
- KaTeX and MathJax accept every LaTeX output with their default
  settings. Nothing is lost silently: what cannot be converted is kept as
  text or left out and reported as a fallback that names the element or
  character concerned, and every input string gets a result, however
  malformed, without an exception or a crash.
- The Python API offers `mathconv.convert` for one formula and
  `mathconv.Converter`, which keeps the formats and options, converts
  batches in input order with the GIL released, and returns `Result`
  objects with the output, the display flag and the fallbacks. The
  `delimiters` option wraps the output in `$…$` and `$$…$$` or in `\(…\)`
  and `\[…\]` to match inline and display formulas, and
  `prefer_carried_tex=True` returns the TeX that a formula carries in an
  annotation or in `alttext`, when it is suitable, instead of converting
  the markup.
- Wheels are available for CPython 3.10 and later on Linux (glibc and
  musl, x86_64 and aarch64), macOS (x86_64 and arm64) and Windows
  (x86_64), one wheel per platform for every Python version. On other
  platforms pip builds mathconv from source, which needs a Rust compiler.
- The Rust engine converts about 240,000 formulas a second on one core of
  an Apple M3 over the benchmark set of the repository, whose formulas
  are weighted like real data, and over a million a second of short
  formulas of at most eight elements.
- Quality is measured on the public mathconv corpus, about 235,000 MathML
  formulas from openly licensed articles, Wikipedia, textbooks and common
  converters. On 20,000 formulas held out for testing, 99.5% convert to
  LaTeX without a fallback and KaTeX and MathJax accept every output; the
  coverage table in the README reports these measures.
- Known limitations: the output is canonical LaTeX rather than the
  author's own TeX, and about 80% of the outputs whose source also gives
  the author's LaTeX look the same when drawn; LaTeX, OMML and AsciiMath
  input are not read; the outputs are checked with KaTeX and MathJax, not
  with a TeX engine; and the API and the output may change before 1.0.
