# Testing

mathconv is tested in four ways, the first three of which run the
same conversion checks:

- **test cases**: small inputs with the exact output expected for them;
- **corpus evaluation**: converting a **corpus**, a large collection of
  real formulas, and measuring the results;
- **fuzzing**: generated inputs that search for crashes and failing
  checks;
- **the benchmark**: a fixed set of formulas whose conversion speed is
  measured and guarded.

## Test cases

A **test case** is a file holding one input, its expected output and
the origin of the input. Every behaviour of mathconv is pinned by
at least one test case, so changing a behaviour means changing or
adding test cases.

Cases live in `tests/cases/`, in one directory per area, named after
the area's tag with `:` written as `-`. Each case is named after the behaviour it shows, in
lowercase words joined by hyphens:

```
tests/cases/fraction/zero-line-in-parentheses.toml
tests/cases/output-text/fraction-next-to-identifier.toml
```

If the name you want is taken, the existing case may already show your
behaviour; otherwise choose a more specific name.

### The case format

A case is a TOML file. The shortest case has four fields:

```toml
input = '<math><mfrac linethickness="0"><mi>n</mi><mi>k</mi></mfrac></math>'
expected = '\genfrac{}{}{0pt}{}{n}{k}'
tags = ["fraction"]
origin = "hand-written"
```

Single-quoted TOML strings keep backslashes as they are; triple single
quotes (`'''`) hold input that spans several lines.

| Field        | Required | Meaning |
|--------------|----------|---------|
| `input`      | yes      | the input string, exactly as the converter receives it |
| `expected`   | yes      | the exact expected output |
| `tags`       | yes      | one or more tags from `tests/cases/tags.toml` |
| `origin`     | yes      | the kind of source and its licence |
| `source`     | no       | the source format; default `mathml` |
| `target`     | no       | the target format; default `latex` |
| `options`    | no       | options for the conversion, such as `{ delimiters = "paren" }` |
| `display`    | no       | the expected display flag; default `false` |
| `taken_from` | no       | where the output is expected to come from; default `markup` |
| `fallbacks`  | no       | the expected fallback codes in order; default none |
| `reference`  | no       | a reference TeX the output must match |

The display flag, `taken_from` and the fallbacks are always checked: a
case that leaves out `fallbacks` asserts that the conversion makes no
fallback.

**Origin** names the kind of source and its licence, so that anyone can
check that the case may be published: `hand-written`, `specification example,
W3C Document License`, `journal XML, CC BY 4.0`, `fuzzing`. It never
holds a URL, a host name or a publisher's name.

**Minimal.** A case holds the smallest input that shows its behaviour.
Before adding an input from a corpus or from fuzzing, remove every
element, attribute and character the behaviour does not need. A
minimal case says exactly what it tests, fails for one reason, and
carries no third-party content beyond a few symbols.

**Tags** group cases across directories. `tests/cases/tags.toml` lists
the allowed tags and their meanings; a case with an unlisted tag fails.
Tags name constructs (`fraction`), stages (`parse`), rewrite rules
(`rule:pair-fences`), fallback codes (`fallback:glyph`) and target
formats (`output:text`).

### Running cases

The case runner is a Rust test that runs each case file as its own
test. Standard test filtering selects cases by path:

```sh
cargo test --test cases                 # every case
cargo test --test cases -- fraction/    # the fraction cases
```

When a deliberate change alters many outputs, regenerate the
`expected` fields from the current outputs, then review the whole diff
of the case files; every changed line must be intended:

```sh
cargo xtask bless tests/cases/fraction/
```

## Conversion checks

Conversion checks are invariants that hold for every input, so any
failure is a bug. In Rust, a **panic** aborts the current operation on
an unrecoverable internal error.

| Check                    | Holds when | Runs on |
|--------------------------|------------|---------|
| No panic                 | the conversion returns a result, without panicking or aborting, for example by overflowing the stack | cases, arbitrary input, corpus, fuzzing |
| No raw tags              | the output contains no raw tag | cases, arbitrary input, corpus, fuzzing |
| No control characters    | the output contains no control character other than tab, line feed and carriage return | arbitrary input, fuzzing |
| Characters accounted for | every token character of the input reaches the output or was removed by a named step | cases, arbitrary input, fuzzing |
| Deterministic            | converting the same input again, alone or in a batch, gives the same result | cases, corpus, arbitrary input, fuzzing |
| Bounded time             | a conversion takes at most a fixed time plus a time in proportion to the length of the input | arbitrary input, fuzzing |
| Renderers accept         | KaTeX and MathJax both accept the converted LaTeX, as described below | cases, corpus |
| Reference match          | the output matches the reference TeX | cases with `reference`; corpus formulas with a `tex` field |

**Characters accounted for.** Built with its `ledger` feature, as the
case runner and the arbitrary input test build it, the engine keeps a
**ledger**: lowering enters each character of each token and text node
it creates, and records the characters a lowering step leaves out, such
as control characters, with the step's name; the rewrite walker marks
the characters of every node a rule drops with the rule's name; and the
writer marks each character it writes, directly or through a command. A
character entered and left unmarked fails the check, which catches
content that disappears silently. Without the feature the ledger does
nothing.

**Renderers accept.** The render check runs the LaTeX output through
KaTeX and MathJax in Node.js, in batches, so that tens of thousands of
formulas take seconds in one process. KaTeX runs with `throwOnError`
set and strict mode `error`, which also rejects input that LaTeX itself
only tolerates, such as a text accent in math mode. One kind of
strictness is not applied: an unknown Unicode character inside `\text`,
which the engine writes with the fallback `unmapped-character`. KaTeX's
default settings accept it, and the check ignores the strict categories
KaTeX raises for it, `unknownSymbol` and, in text mode,
`symbolNotInFont`. Every other strict category stays an error, including
`unicodeTextInMathMode`, which KaTeX raises for characters in math mode
and never inside `\text`. MathJax runs its TeX
input with its default packages plus `textmacros`, without `noundefined`
(which would show an undefined control sequence as red text instead of
failing), and any parse error fails the check. The renderer versions are
pinned in `tools/render-check/package.json` and its lock file, and the
settings live in `tools/render-check/render-check.mjs`. Carried TeX is
returned as its author wrote it and is not checked.

`cargo xtask render` runs the check on the LaTeX output of every test
case that has a LaTeX target, with the delimiters left off, and on every
output shown in the examples of [LaTeX output style](04-latex-style.md). It
prints each rejection with the input, the output and the renderer's
message. The same check runs in `cargo xtask check`, which fails with
installation instructions when Node.js or the packages are missing.

**Reference match.** A **reference TeX** is LaTeX known to show the same
formula: the `reference` field of a case, or the `tex` field of a
corpus row. The output matches it when KaTeX renders both to the
same MathML, after both are reduced to element names and text, so `x^2`
matches `x^{2}`. A mismatch fails a case; in a corpus, the match rate
is a measurement, because reference TeX is often written differently from
the markup beside it, and a corpus reference first passes through the
[reference rules](#reference-rules-normalisation-and-clusters).
[Corpus evaluation](#corpus-evaluation) describes the measurement.

## Corpus evaluation

The public corpus lives in the Hugging Face dataset
[mathconv-corpus](https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus),
not in the repository. Each row holds one MathML formula from an
openly licensed document, with its source, producer and licence, and,
for part of the rows, reference TeX. Only formulas whose source licence
permits redistribution are published. To request the removal of a
formula, open an issue with the
[removal-request form](https://github.com/viktor-shcherb/mathconv/issues/new/choose);
the rows are removed in the next revision of the dataset and are
excluded from tests.

The corpus has two splits, assigned by document so that no document
contributes to both. `dev` is for developing the converter: read it and
study it. `test` is for reporting: use it to measure, not to tune
the converter. The **evaluation sample** is a fixed draw from `test`,
stratified by source and producer, small enough to evaluate on every
check; the README table measures it. The repository pins the dataset
revision and the checksum of each file it downloads, so every
evaluation reads the same formulas.

Other corpora are large and often under licences that forbid
redistribution, so they stay outside the repository too.

```sh
cargo xtask eval                  # the pinned evaluation sample; rewrites the README table
cargo xtask eval --check          # fails if the README table is out of date
cargo xtask eval --split dev      # the whole development split; prints the scorecard only
cargo xtask eval --corpus <path>  # a local corpus; prints the scorecard only
```

`--split dev` and `--split test` download the compressed split file
once into `target/xtask/` and evaluate all of its formulas, which takes
several minutes; the render check answers are cached in `target/eval/`
for the next run. Use it to find where the converter fails, then read
the scorecard's failure lists. `--split` and `--corpus` never touch the
README.

A corpus is a JSON Lines file, a gzip-compressed one (`.jsonl.gz`), or a
directory whose `.jsonl` and `.jsonl.gz` row files are read in name
order; files ending in `.documents.jsonl` and hidden files are skipped.
Each line is an object with at least the fields `id`, `mathml` and
`source`, as in the public corpus. Three optional fields add
measurements:

| Field      | Holds |
|------------|-------|
| `producer` | the tool or publisher that wrote the MathML; the scorecard groups by it as well as by `source` |
| `tex`      | reference TeX for the formula, or null |
| `tex_kind` | `author` for TeX written by a person, `normalised` for TeX produced by a tool that rewrites it |

The command streams the files, skips a pair of `source` and `id` that
repeats within a file, and converts each remaining formula for every
pair of a source format and a target format that the engine supports,
with default options. For the LaTeX target it also sends every output
to the render check. It prints a **scorecard** and writes it to
`target/eval/scorecard.txt`.

### Measures

For each pair, for the whole corpus, for each `source` value and for
each `producer` value, the scorecard gives:

- the number of formulas evaluated and the share **converted without
  fallback**, that is, with no fallback code recorded, so that every
  element, entity and character was converted;
- the throughput in formulas per second on one core, measured on a
  release build with one reused workspace;
- for the LaTeX target, the share of outputs **accepted** by KaTeX and
  by MathJax, with the settings of the [render check](#conversion-checks);
- for formulas with a `tex` field, separately for each `tex_kind`, the
  agreement with the reference at two levels, which
  [the next section](#reference-rules-normalisation-and-clusters)
  defines:
  - **renders like the reference**: KaTeX renders the output and the
    reference, after the reference rules, to the same MathML;
  - **identical after normalisation**: the output and the reference,
    after the reference rules and the normalisation, are the same
    string.

  A reference that KaTeX rejects, such as one that uses macros defined
  elsewhere in its document, cannot be compared. It is counted
  separately, by reason, and left out of both denominators.

Beside the measures, the scorecard lists what to fix first. For the
whole corpus it lists the 20 most frequent entries of each kind, and for
each group the 5 most frequent, each with its number of formulas and up
to three example ids:

- **fallback signatures**: a fallback code with its detail, usually an
  element name or a character;
- **renderer rejections**: the renderer and its error message, with the
  position and the quoted input removed so that equal errors group;
- **first differences**: for outputs that disagree with their
  reference, the output's token and the reference's token at the first
  place the two normalised strings differ, for example output `\limits`
  vs reference `_`. One list holds outputs that render differently and
  one holds outputs that render the same but are spelled differently.

For each kind of reference the scorecard also counts how many references
each [reference rule](#reference-rules-normalisation-and-clusters)
changed and how many were excluded, by reason.

### Reference rules, normalisation and clusters

A reference is what an author typed, and an author's TeX often asks for
something that the canonical output never writes: an old font switch, a
forced size, a spacing command that no MathML records. The comparison
should measure the engine against what the author meant, so the
**reference rules** rewrite such a choice into the spelling that the
[style rules](04-latex-style.md) write, or remove it where the engine
writes nothing for it. They apply to the reference before it is
rendered or compared, never to the output, and each follows from a
style rule:

| Rule                 | Rewrites in the reference                                                                                                                                                           | Because                                                                                                              |
|----------------------|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|----------------------------------------------------------------------------------------------------------------------|
| old font switches    | `{\rm x}` to `\mathrm{x}`, likewise `\bf`, `\it`, `\cal`, `\sf` and `\tt`; a switch reaches to the end of its group or table cell                                                   | L1 maps variants to the `\math…` commands                                                                            |
| infix fractions      | `{a \over b}` to `\frac{a}{b}`, `\choose` to `\binom`, `\atop` to `\genfrac`                                                                                                        | F1 and F2 write `\frac`, `\binom` and `\genfrac`                                                                     |
| fraction styles      | `\dfrac` and `\tfrac` to `\frac`, `\dbinom` and `\tbinom` to `\binom`                                                                                                               | the markup records no request for a style, and F1 writes `\frac`                                                     |
| style switches       | `\displaystyle`, `\textstyle`, `\scriptstyle` and `\scriptscriptstyle` removed                                                                                                      | no rule writes a style switch                                                                                        |
| limits placement     | `\nolimits` removed, and `\limits` removed unless an integral precedes it                                                                                                           | U1 writes `\limits` only for the items of an integral                                                                |
| left and right       | `\left` and `\right` removed around content without a fraction, root, table, under or over construct, large operator or function name that takes limits; a dot delimiter is dropped | B1 and B2                                                                                                            |
| manual sizes         | `\big`, `\Big`, `\bigg`, `\Bigg` and their `l`, `r` and `m` forms removed, the delimiter kept                                                                                       | B1 writes no manual size                                                                                             |
| display environments | `align`, `flalign`, `gather`, `multline` and `alignat`, starred or not, to `aligned`, `gathered` or `alignedat`; `equation` to its content                                          | M1 writes the inner environments, and the display-only ones need display mode and number their lines, which M4 drops |

A fence whose content may be tall stays as the author wrote it when the
TeX alone cannot tell, as for a function name that takes limits:
whether it is set below depends on the display mode, which is the
engine's decision. The scorecard counts, for each kind of reference,
the references that each rule changed, so that the size of each effect
is visible, and the references that KaTeX rejects after the rules, by
reason: an undefined control sequence, such as a macro of the author's
document, a private-use character, or another error. These stay a
reason to exclude a reference and are never rewritten.

The two measures claim different things:

- **Renders like the reference** says that the output shows the formula
  as the reference, once the rules have removed the reference's choices
  that the engine never writes. It ignores the spelling: `\rightarrow`
  and `\to` render alike. It is exactly as strict as KaTeX's MathML,
  reduced to element names and text: an output that KaTeX builds other
  elements for, such as `\mathrm` where the reference has
  `\operatorname`, counts as different.
- **Identical after normalisation** says that the output is spelled as
  the reference, after the rules, white space and script braces below.
  It is stricter: strings that are identical after normalisation render
  alike, and `\rightarrow` against `\to` is a difference.

The normalisation changes the spelling of a TeX string and nothing
that affects how it renders. It applies to the output as well as the
reference, so a difference in white space or in the braces below never
counts against the output:

- white space is removed, except one space after a control word that
  a letter follows (`\alpha x`) and inside the argument of a text
  command (`\text`, `\textrm`, `\mbox` and similar), where a run of
  white space becomes one space;
- the braces around a script that is a single character, control word
  or control symbol, or one font or accent command with its argument
  (`\text`, `\mathrm`, `\mathbf`, `\hat` and similar), are removed, so
  `x^{2}` becomes `x^2` and `x_{\text{a}}` becomes `x_\text{a}`.

Braces around other command arguments (`\frac{a}{b}`), around longer
scripts and around a base are kept, as are all commands that the rules
do not rewrite. A reference that spells a thing another way, such as
`\to` for `\rightarrow`, therefore differs, and the first-difference
lists show it.

The first difference is found on the normalised strings split into
tokens: a control word or control symbol, the whole argument of a text
command (shown as `{text}`, so two `{text}` tokens mean the text
differs), or any other single character. The clusters are the pairs of
the output's and the reference's first differing token, with `(end)` for
a string that ends first. The pair depends only on the two strings, so
runs agree, and ordering by count then by pair makes the lists
deterministic. The method is deliberately plain: it names the first
point of disagreement, which is usually the style choice, and a pair
that appears in many unrelated formulas is a systematic difference.

### The render cache

Rendering is the slowest part of the evaluation. Answers are kept in
`target/eval/render-cache-<digest>.jsonl`, keyed by the digest of the
request, which holds the output, the reference and the display flag.
The digest in the file name covers the KaTeX and MathJax versions and
`render-check.mjs`, so a new renderer or new settings start a new cache
and delete the old one. With a warm cache the evaluation does not
start Node.js. Node.js and the packages of the render check must still
be installed, and their absence is an error with installation
instructions, as for `cargo xtask render`.

### The coverage table

The README holds a table with one row per supported pair: the formulas
evaluated, the share converted without fallback, the share accepted by
KaTeX and by MathJax (a dash for a target that is not LaTeX), and the
share that renders like the reference for each reference kind (a dash
when the corpus has no reference of that kind). The table sits
between the marker comments
`<!-- coverage:start -->` and `<!-- coverage:end -->` and is never
edited by hand. `cargo xtask eval` rewrites it, and `cargo xtask check`
fails when it differs from a fresh evaluation, so a change that alters
coverage includes the new table. Each column is one entry in the
`COLUMNS` list of `xtask/src/eval/report.rs`, so adding a measurement
means adding an entry.

The corpus is pinned in `xtask/src/eval.rs` by the commit of the
dataset and the SHA-256 checksum of `data/formulas.jsonl` at that
commit. The file is downloaded into `target/xtask/` and verified. To
move to a newer corpus, set both constants to the new commit and the
checksum of its file, run `cargo xtask eval`, and commit the new table
with the new constants.

## Arbitrary input

`crates/mathconv-cases/tests/arbitrary_input.rs` runs the conversion
checks that need no renderer on every `cargo test`: random bytes,
random markup built from fragments of every element, each test case
input cut at twelve points, and long inputs such as deep nesting closed
by unmatched tags. The checks live in `crates/mathconv-cases/src/checks.rs`,
which the fuzz targets use as well. They run every converter, that is,
every source format with and without carried TeX and every target
format with each delimiters option, and require each conversion to
finish within two seconds, which catches superlinear behaviour.

## Documentation examples

`tests/python/test_documents.py` runs the Python examples of the README
and of [Usage](02-usage.md) against the installed package. An example
is a statement followed by its value in a comment, as in
`# 'x^2'`, either on the same line or on the next, and the value may be
followed by `:` and an explanation. The test fails when a statement
gives another value, so the documents cannot drift from the engine.

## Fuzzing

Fuzzing runs the conversion checks that need no renderer on large
numbers of generated inputs. It uses
[cargo-fuzz](https://rust-fuzz.github.io/book/cargo-fuzz.html), which
drives libFuzzer: a coverage-guided fuzzer that keeps every input that
reaches new code and mutates the kept inputs to find more. The two
targets in `fuzz/` run the checks of the arbitrary input test on every
converter, as listed in the [conversion checks](#conversion-checks),
and compare each result with the results of converting the input again
in the same workspace and in a fresh one. The time limit of one
conversion is 100 ms plus 5 µs for each byte of input, so that an input
whose conversion time grows faster than its length is reported, while a
busy machine, which runs the instrumented build several times slower
than a release build, does not cause false alarms.

- `parse_and_convert` takes arbitrary bytes, read as lossy UTF-8, and
  finds crashes and failed checks on broken markup. Its seed corpus
  holds the inputs of the test cases and the benchmark formulas, and
  `fuzz/mathml.dict` lists element, attribute and entity names, markup
  syntax and the characters that the converter treats specially, such as
  invisible operators, combining marks and control characters.
- `structured` builds MathML from a grammar of every element the reader
  knows, content markup included with its operators, qualifiers,
  constructors, numbers with separators, long products and applications
  nested past the depth limit, with attributes of plausible and implausible values, entity
  references, namespace prefixes, comments and other markup, annotations
  of many encodings, tables of up to 150 rows and columns, rows of
  thousands of items, nesting up to and past the depth limit, and long
  runs of one character and of combining marks. It breaks some of the
  markup on purpose, with a missing or wrong closing tag, an unquoted
  attribute or a cut-short entity. The grammar reads the lengths of
  runs and rows from the input as numbers, so inputs of a few bytes
  describe formulas of hundreds of kilobytes, and it reaches the
  lowering, rewrite and writer code that random bytes rarely get to.

```sh
cargo xtask fuzz                         # each target for 60 seconds
cargo xtask fuzz --seconds 300 structured
```

The command writes the seeds to `fuzz/corpus/`, runs each target for the
given time and fails on a finding. It prints the path of the
reproducer in `fuzz/artifacts/<target>/`, a command that replays it, and
a command that minimises it with `cargo fuzz tmin`. The directories
`fuzz/corpus/` and `fuzz/artifacts/` are not tracked by Git; the seeds
are written from the test cases and the benchmark formulas on each run.
Running the targets needs a nightly Rust toolchain and cargo-fuzz, as
described in [Contributing](../CONTRIBUTING.md#development-setup).

`cargo xtask check` does not run the fuzz targets, which need a nightly
toolchain and minutes of run time, so that the check stays fast. The
`fuzz` workflow of continuous integration runs each target for two
minutes on every pull request and every push to `dev`, and the
`fuzz-daily` workflow runs each for an hour on `dev` every day. The
daily run restores the corpus of the previous one from a cache, minimises
the corpus it grew with `cargo fuzz cmin` and saves it; the short runs
restore that corpus and do not save it, because a run replays the whole
corpus before it mutates anything, and a corpus that every change grew
would soon take all of the two minutes to replay. A finding fails the
job and uploads the reproducer as an artifact.

An input that fails a check is minimised and then becomes a regression
test. A small input whose output is stable becomes a test case, tagged
by the construct it concerns and with the origin `fuzzing`; an input
that is long, such as a run of tens of thousands of characters, becomes
a test in the arbitrary input test. The fix goes with it.

## The benchmark

The benchmark measures how fast mathconv converts a fixed set of
formulas. The set lives in `bench/formulas/`, one file per kind of
formula and one formula per line, and is frozen: it changes only in a
commit that says why. It is weighted like real data, where the median
formula has 5 elements and one in a hundred has more than 48. Of the
2,147 formulas of presentation markup in the set, 82% have at most 8 elements and the median
is 5.

| File | Formulas | Holds |
|------|----------|-------|
| `tokens-small.txt` | 1200 | real formulas of at most 8 elements without scripts, fractions or tables: single tokens, signs, units, short rows |
| `scripts.txt` | 700 | real formulas with subscripts, superscripts, accents, fractions and roots, up to 60 elements |
| `rows.txt` | 100 | real formulas of 9 to 20 elements made of rows, text, fences and spaces |
| `tables.txt` | 22 | real tables, and synthetic matrices and labelled equation systems |
| `content.txt` | 36 | synthetic content markup: rate laws, rules and function definitions shaped like those of systems-biology models, content generated from TeX, constructors, malformed applications, a product of 300 factors and applications nested 80 deep |
| `large.txt` | 26 | real formulas of more than 60 elements, and synthetic formulas of about 1,000 elements |
| `malformed.txt` | 87 | synthetic broken markup: truncated, unclosed and misordered tags, bad entities, stray text, unusual structure |
| `pathological.txt` | 12 | synthetic formulas that stress one dimension: nesting up to and beyond the depth limit, a row of 3,001 children, 1,100 entity references, a text run of 16,000 characters, 300 attributes |

`bench/formulas/manifest.toml` lists every file and, for each line, its
source: a row of the public corpus, with its document, source and
licence, or a described synthetic formula. A test checks that every
line has exactly one entry. `ATTRIBUTION.md` credits the documents the
real formulas come from. Only formulas whose source licence permits
redistribution are included.

```sh
cargo xtask bench
```

builds the benchmark driver in release mode and prints, for each file
and each pair of source and target formats, the formulas converted per
second on one core with a reused workspace, the best of several runs.
Where Cachegrind runs, it also prints the instructions executed by one
pass over each file. The whole command takes under a minute.

### The benchmark gate

Time measurements on shared machines vary by several percent from run
to run, so the gate counts executed processor instructions instead,
using Valgrind's Cachegrind, which runs on Linux.

```sh
cargo xtask gate
```

builds the driver from the current tree and from the commit the change
is based on, runs both on the current tree's formulas, and compares the
instructions of one pass, for each file and pair. The base is the merge
base with `origin/dev`; for a tree that is already on `dev` or `main`
it is the previous commit; `--base <revision>` names another.

A change that lets the engine convert something it skipped before
runs more instructions without being slower at the same work, so the
gate compares the results of the two trees before it applies a limit.
For every formula, the driver computes a digest of the output, the
display flag, where the output came from and the fallbacks, in both
trees. A formula with the same digest in both trees does the same
work; a formula whose digest differs has changed behaviour.

- The formulas with unchanged results are held to the limits. The gate
  fails when they execute more than 1% more instructions in total, or
  more than 3% more in any one file and pair. In a file where some
  formulas changed, the unchanged ones are measured as a file of their
  own, so a slowdown in unchanged conversions still fails.
- The files with changed results are printed in a second group, with
  their change and the number of formulas whose result changed, and are
  not subject to the limits. A large cost there is visible in the report, and a change
  that touches few formulas but costs a lot shows as a small count next
  to a large increase.

The report shows both groups and names the file, pair and increase
for every limit that fails.

A pass is measured as the difference between a run that converts the
file twice and one that converts it once, which leaves out the start of
the program, the reading of the file and the growth of the workspace.
The count is the same on every run of the same code, so the limits
carry no allowance for noise.

Continuous integration runs the gate on every pull request, against the
`dev` commit it is based on, and on every push to `dev` or `main`,
against the previous commit. On systems other than Linux the command
compares wall-clock times instead, with the same two groups, labels the comparison as
such, and only warns when the total grows by more than 5% or a file and
pair by more than 25%; the authoritative gate is the one in continuous
integration.

### The allocation check

The design rule that no memory is allocated per node or per character
is verified by a test in `bench/tests/allocation.rs`. It installs a
counting allocator, converts the whole benchmark set once to warm the
workspace up, converts it again, and counts the allocations of the
second pass for each pair. The count is zero. The test records the
count it expects and fails when the engine allocates a different number
of times, so a change that adds an allocation to the conversion path
fails `cargo xtask check`.
