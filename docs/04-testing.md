# Testing

mathconv is tested in five ways:

- **test cases**: small inputs with the exact output expected for them;
- **conversion checks**: properties that every conversion must have,
  run on every test case and every formula converted in testing;
- **corpus evaluation**: converting a **corpus**, a large collection
  of real formulas from one source, and measuring the results;
- **fuzzing**: random inputs that search for crashes and broken
  properties;
- **the benchmark**: a fixed set of formulas whose conversion speed is
  measured and guarded.

## Test cases

A **test case** is one file holding one input, its expected output, and
where it came from. Every behaviour of mathconv is pinned by at least
one test case. Changing a behaviour means changing or adding test
cases.

### Where cases live

Test cases live in `tests/cases/`, in one directory per area:

| Directory        | Covers                                              |
|------------------|-----------------------------------------------------|
| `parse/`         | tolerant parsing: entities, prefixes, unclosed tags |
| `annotation/`    | annotation selection and carried TeX                |
| `token/`         | identifiers, numbers, operators, variants, characters |
| `text/`          | text and string literals                            |
| `row/`           | rows, spacing between items                         |
| `fraction/`      | fractions                                           |
| `script/`        | scripts, primes, left scripts                       |
| `under-over/`    | under and over, accents, limits                     |
| `root/`          | roots                                               |
| `fence/`         | fences and fence pairing                            |
| `table/`         | tables and their environments                       |
| `enclosure/`     | enclosures                                          |
| `space/`         | spaces and line breaks                              |
| `phantom/`       | phantoms                                            |
| `fallback/`      | unknown content and every fallback code             |
| `display/`       | display flag and delimiters                         |
| `text-output/`   | the text writer                                     |
| `fuzz/`          | inputs found by fuzzing                             |

Each case is one file named after the behaviour it shows, in lowercase
words joined by hyphens, with the extension `.toml`:

```
tests/cases/fraction/zero-line-in-parentheses.toml
tests/cases/fence/bars-pair-by-position.toml
```

Because each case is its own file, many people can add cases at the
same time without touching the same file. If the name you want is
taken, the existing case may already show your behaviour; otherwise
choose a more specific name.

### The case format

A case is a TOML file. The shortest case has four fields:

```toml
input = '<math><mfrac linethickness="0"><mi>n</mi><mi>k</mi></mfrac></math>'
expected = '\genfrac{}{}{0pt}{}{n}{k}'
tags = ["fraction"]
origin = "hand-written"
```

Use single-quoted TOML strings, which keep backslashes as they are.
Use triple single quotes (`'''`) for input that spans several lines.

| Field       | Required | Meaning |
|-------------|----------|---------|
| `input`     | yes      | the input string, exactly as the converter receives it |
| `expected`  | yes      | the exact expected output |
| `tags`      | yes      | one or more tags from `tests/cases/tags.toml` |
| `origin`    | yes      | the kind of source and its licence; see below |
| `source`    | no       | the source format; default `mathml` |
| `target`    | no       | the target format; default `latex` |
| `options`   | no       | options for the conversion, such as `{ delimiters = "paren" }` |
| `display`   | no       | the expected display flag; default `false` |
| `taken_from` | no      | where the output is expected to come from; default `markup` |
| `fallbacks` | no       | the expected fallback codes in order; default none |
| `reference` | no       | a reference TeX the output must match; see [Reference TeX](#reference-tex) |

The display flag, `taken_from` and fallbacks are always checked. A case that
leaves out `fallbacks` asserts that the conversion makes no fallback.

### Origin

`origin` names the kind of source the input came from and the licence
it is under, so that anyone can see the case may be published.
Examples:

- `hand-written`
- `specification example, W3C Document License`
- `journal XML, CC BY 4.0`
- `fuzzing`

`origin` never holds a URL, a host name or the name of a publisher.
The rule that no conversion rule names a data source covers test cases
in the same way. What the case shows is said by its file name.

### Keep cases minimal

A case holds the smallest input that shows its behaviour. Before
adding an input from a corpus or from fuzzing, remove every element,
attribute and character that the behaviour does not need. A minimal
case says exactly what it tests, fails for one reason, and carries no
third-party content beyond a few symbols.

### Tags

Tags group cases across directories, such as all cases of one rewrite
rule. The allowed tags and their meanings are listed in
`tests/cases/tags.toml`. A case with a tag not in that list fails. Tags
name constructs (`fraction`), stages (`parse`), rules
(`rule:pair-fences`), fallback codes (`fallback:glyph`) and formats
(`output:text`).

### Running cases

The case runner is a Rust test that reads every file in `tests/cases/`
and runs each as its own test. Standard test filtering selects cases
by their path:

```sh
cargo test --test cases                 # every case
cargo test --test cases -- fraction/    # the fraction cases
```

When a deliberate change alters many outputs, rewrite the `expected`
fields from the current outputs:

```sh
cargo xtask bless tests/cases/fraction/
```

Then read the whole diff of the case files. Every changed line must be
a change you intend.

## Conversion checks

These checks run on every conversion made by the case runner, the
corpus evaluation and the fuzzers. They hold for every input, so a
check failure is a bug, whatever the input.

| Check | Holds when | Where it runs |
|-------|------------|---------------|
| No panic | the conversion returns a result | cases, corpus, fuzzing |
| No raw tags | the output contains no `<` followed by a letter, `/`, `!` or `?` | cases, corpus, fuzzing |
| Characters accounted for | every character of every token in the input appears in the output, or was removed by a named rule | cases, corpus, fuzzing |
| Deterministic | converting the same input again, alone or inside a batch, gives the same result | cases, corpus, fuzzing |
| Renderers accept | KaTeX and MathJax both accept the LaTeX output without error | cases, corpus |
| Reference match | the output matches the reference TeX | cases with `reference`; corpus formulas with carried TeX |

### Characters accounted for

Every character of the input's tokens must reach the output or be
removed on purpose. The test build of the engine keeps a **ledger**:
lowering enters each token character; the writer marks each one it
writes, directly or through a command; a rewrite rule or lowering step
that removes characters marks them with its name. A character left
unmarked at the end fails the check. This catches content that
disappears silently.

### Renderers accept

The render check runs the LaTeX output through KaTeX and MathJax in
Node.js, in batches. KaTeX runs with `throwOnError` set and strict mode
`error`. MathJax runs its TeX input with its default packages plus
`textmacros`, and any parse error fails the check. The exact versions
and settings are pinned in `tools/render-check/`. The check runs on
every case with LaTeX output and every corpus formula.

### Reference TeX

A **reference TeX** is LaTeX known to show the same formula: the
`reference` field of a case, or the carried TeX of a corpus formula.
The output matches it when KaTeX renders both to the same MathML,
after both are reduced to element names and text. This compares
formulas by what they show, so `x^2` matches `x^{2}`.

In the case runner, a mismatch with a `reference` field fails the
case. In the corpus evaluation, the match rate is a measurement:
carried TeX is often written differently from the markup beside it.

## Corpus evaluation

Corpora are large and often under licences that do not allow
redistribution, so they are kept outside the repository. Each corpus
is described by a manifest in `eval/corpora/`: its name, where its
files are, its format, and its licence.

```sh
cargo xtask eval eval/corpora/<name>.toml
```

converts every formula of the corpus, runs the conversion checks, and
writes a **scorecard**: the number of formulas, the failures of each
check with example inputs, the count of each fallback code, the
reference match rate, and the throughput. Scorecards are compared
between versions to see what a change does on real data. A check
failure found this way becomes a minimal test case.

## Fuzzing

Fuzzing feeds the engine large numbers of generated inputs and runs
the conversion checks that need no renderer on each. It uses
`cargo fuzz`. There are two targets in `fuzz/`:

- `parse_and_convert` takes arbitrary bytes as input. It finds crashes
  in the parser on broken markup.
- `structured` builds MathML from a grammar of real element names,
  attributes, entities and nesting, including unclosed and misordered
  tags. It reaches deep into lowering, rewriting and writing.

Both targets start from the inputs of the test cases.

Every change runs each target for two minutes. A longer run happens
daily on `main`. An input that breaks a check is reduced to a minimal
input and becomes a test case in `tests/cases/fuzz/`, together with
the fix.

## The benchmark

The benchmark measures throughput: formulas converted per second on
one core, using a batch with one workspace.

### The benchmark set

The benchmark set is the inputs of all test cases plus the formula
files in `bench/formulas/`. Those files hold real formulas in one
formula per line, chosen to match the mix found in practice: mostly
short inline formulas, some long display formulas and tables. Each
file is listed in `bench/formulas/manifest.toml` with its source and
licence; only formulas whose licence allows redistribution are
included.

Run the benchmark locally with:

```sh
cargo xtask bench
```

It prints formulas per second for each file of the set.

### The benchmark gate

Time measurements on shared machines vary by several percent from run
to run. The gate therefore counts executed processor instructions,
which vary by far less, using Valgrind's Cachegrind on Linux.

The gate builds the engine twice: from the change and from the `main`
commit it is based on. It runs both on the benchmark
set of the change and compares the instruction counts. The gate fails
when the change executes more than 1% more instructions in total, or
more than 3% more on any one file of the set.

Cachegrind runs on Linux. On other systems, the gate runs inside a
Linux container.

A change that fails the gate does not land as it is. Find the cost and
remove it. A change that must be slower to be correct lands only with
the explicit approval of the project owner, who decides the direction
of mathconv. Its commit message states the measured cost and the
reason.
