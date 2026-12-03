# Changelog

Release notes for every version of mathconv, newest first. Unreleased
changes are described by the fragments in [`changes/`](changes).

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
