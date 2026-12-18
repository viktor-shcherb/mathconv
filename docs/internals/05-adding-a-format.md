# Adding a reader or a writer

What a new source or target format needs: its declaration and feature, the reader or writer itself, its tables, tests, measurements, documentation and website page.

A format is added in one change that leaves every check passing. Paths
in code are relative to `crates/mathconv/` unless they start at the
repository root. Read [Architecture](01-architecture.md#formats-in-code)
first; this page lists where each part goes.

## Declaration and feature

Every format is one line of the `formats!` declaration at the end of
`src/formats.rs`: its name as users write it, the Cargo feature that
builds it, the variant of `Source` or `Target` with its options type, and
the type that implements it.

```rust
formats! {
    sources {
        "mathml", "read-mathml": MathMl(MathMlSourceOptions) => crate::read::mathml::MathMl;
        "latex", "read-latex": Latex(LatexSourceOptions) => crate::read::latex::Latex;
    }
    targets { … }
}
```

The first format of each role is the default, so a new format goes
after the existing ones. The feature is `read-<format>` for a reader and
`write-<format>` for a writer. Add it to `Cargo.toml`, in the `default`
list and as a line of its own, and to the `compile_error!` condition in
`src/lib.rs` that requires a reader or a writer. Its module in
`src/read/mod.rs` or `src/write/mod.rs` is built under the feature.

The options type implements `FormatOptions`: `DEFAULT`, `INFO` with
each option's name, values, default and a one-line summary, and `set`,
which receives a value already checked against `INFO`. A target that can
write the formula's carried TeX sets `TAKES_CARRIED_TEX`. Nothing else
lists options: the Python and JavaScript bindings pass names through
`Converter::from_names`, which checks them against the declaration, and
the conversion checks try each value. A format without options
declares an empty struct, as `TextOptions` does.

## A reader

A reader is a module of its own, `src/read/<format>/`, with a type that
implements `Reader`:

- `Buffers` is what the reader keeps between its two steps, usually its
  syntax tree. The workspace holds one for each reader, so it grows to
  fit the largest formula and is reused.
- `parse` reads the input into the buffers and returns the display flag.
  It returns `None` for input that holds no formula, which the converter
  records as `no-math`. A format that carries TeX, as MathML does in its
  annotations, returns the first carried TeX that the target's function
  accepts, and says in `prefers_carried_tex` when its options ask for it.
- `lower` builds the math tree through the tree builder, `Build`, and
  nothing else of the workspace. It appends nodes in pre-order with
  `open`, `close`, `leaf` and `text_leaf`, refers to the input for text it
  keeps as written and writes text that differs to the end of the scratch
  buffer, enters every character of a token or text node in the ledger,
  and records a fallback for what it cannot convert. The tree it builds
  is valid and no deeper than the limit of `tree/`.

Parse once, forward, with byte searches, and keep to the rules of
[the storage](01-architecture.md#storage): no allocation per node, no
copy of text that does not change. A reader of a format written in XML
uses the scanner and entity decoding of `src/markup/` and recognises its
own element names, as the MathML parser does; add its feature to the
conditions on `markup` in `src/lib.rs` and on the entity table in
`src/tables/mod.rs`. Operators take their properties from the operator
dictionary in `src/tables/`, letters their variant from the table of
styled letters.

A reader's fallback codes are variants of `FallbackCode` in
`src/lib.rs`, each with its name and its place in `ALL`, and rows of the
fallback table in the user guide. A rewrite rule that cleans up a habit
of the new format's producers names the format in the `sources` of its
scope, `Scope::Formats`. The rules scoped to other sources do not apply
to the new reader; extend a rule's scope where the same habit occurs.

## A writer

A writer is a module of its own, `src/write/<format>/`, with a type that
implements `Emitter`. It handles every node kind. A linear notation,
such as Typst or AsciiMath, implements `Format` and uses the walk of
`src/write/mod.rs` and the analysis of `src/write/under_over.rs`, as the
LaTeX and text writers do. A notation written as markup, such as MathML
or Office Math, has a walk of its own. The writer marks each character
it writes in the ledger, records `unmapped-character` and the other
fallbacks of writing, and writes equal trees as equal strings.

How the format spells a character or a name is a side table keyed as
the shared tables are, `src/tables/<format>/`, as `src/tables/latex/` is
for LaTeX. When `unicode.xml` provides the spellings, `cargo xtask
tables` generates the side table; otherwise it is committed with a
note of its source. The `targets` of a rule's `Scope::Formats` list the
targets that need it: add the new target to `drop-invisible-operators`
when the format cannot write invisible operators. A target whose output
another reader reads takes the rules of that reader that change what it
reads, as MathML takes `unwrap-single-line-tables`, so that its output
converts to itself.

## Tests

Cases for the new format go in `tests/cases/`, one TOML file each, with
the `source` or `target` field naming it, as [Testing](03-testing.md#test-cases)
describes; tags come from `tests/cases/tags.toml`. The conversion checks
take every pair and every option from the declaration, so they cover the
new format as soon as it is declared, and `cargo xtask features` lints
and tests it alone with each format of the other role. The case runner
and the conversion checks fail on output that looks like a raw tag, and
the check for a second script applies to the `latex` target; a writer of
a markup format changes those checks for its target in the same change.

## Coverage, speed and size

The benchmark driver, the gate and CodSpeed run every pair of the
build on the files of its source format: a new reader adds its files
in `bench/formulas/<format>/`, listed in the manifest, with a row for
each new pair in the allocation check. The README has a coverage table
for each target format, with a row for every source format that the
evaluation sample holds; a new target gets its table, with the columns
of `COLUMNS` in `xtask/src/eval/report.rs` that apply to it; the evaluation converts each row with the pairs of its `format`,
and a LaTeX row with the macro definitions of its document. KaTeX and
MathJax judge only LaTeX output, and LaTeX input.

`cargo xtask size` measures what the new feature adds; commit the
measurement of the `size` job as `bench/size.json` and run
`cargo xtask size --docs`, as [Size](04-benchmarks.md#size) describes.

## Documentation and website

`cargo xtask formats` writes the formats sentence and the table of
options of [Conversion options](../guide/04-options.md) and the format
and option types of the TypeScript declarations. Describe each option
in its section of that page. A reader gets a guide page of the input it
supports, as [Supported MathML](../guide/06-supported-mathml.md) is for
MathML, and a writer a page of the rules of its output, as
[LaTeX output style](../guide/12-latex-style.md),
[Text output](../guide/13-text-output.md) and
[MathML output](../guide/14-mathml-output.md) are. Number a new page
within its group of the guide, Supported input or Reference, and list it
there in `docs/README.md`; the website's navigation shows the same
groups.

The website has a page for every pair of the coverage table, built from
`site/conversions/<source>-to-<target>.md`, and its build fails while
one is missing. The index of the conversions and their navigation add
the new format's row or column themselves. The worked examples of the website, in `site/examples/`,
are MathML files, `NN-slug.xml`, LaTeX files, `NN-slug.tex`, and text files, `NN-slug.txt`, so the
pages of a new target can show them, and a new source needs examples in
its own format first, with their file extension added to
`xtask/src/site/examples.rs`.

Add a change fragment under `changes/` that names the new format.

## Checks

```sh
cargo xtask features
cargo xtask size
cargo xtask check
```
