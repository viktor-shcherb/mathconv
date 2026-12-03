# Project layout

This document shows where each part of mathconv lives and gives the
rule for where new code goes.

## The tree

```
mathconv/
├── Cargo.toml                 Rust workspace: members, shared lints, release profile
├── pyproject.toml             Python package metadata and maturin build settings
├── README.md
├── LICENSE                    MIT licence of mathconv
├── NOTICE                     W3C Software Notice for data derived from unicode.xml
├── docs/                      these documents
├── crates/
│   ├── mathconv/              the engine crate
│   │   ├── src/
│   │   │   ├── lib.rs         public API: converter, formats, options, result
│   │   │   ├── workspace.rs   the workspace and its buffers
│   │   │   ├── tree/          the math tree: node kinds, storage, building, walking
│   │   │   ├── read/
│   │   │   │   └── mathml/    the MathML reader
│   │   │   │       ├── parse.rs       parser and MathML tree
│   │   │   │       ├── annotation.rs  annotation selection and carried TeX
│   │   │   │       └── lower.rs       lowering into the math tree
│   │   │   ├── rewrite/       one file per rewrite rule; mod.rs holds the order
│   │   │   ├── write/
│   │   │   │   ├── latex/     the LaTeX writer
│   │   │   │   └── text/      the text writer
│   │   │   └── tables/        generated tables: symbols, entities, operator dictionary
│   │   ├── tests/
│   │   │   └── cases.rs       the test case runner
│   │   └── benches/           the benchmark driver
│   └── mathconv-python/       the binding crate (PyO3)
│       └── src/lib.rs
├── python/
│   └── mathconv/
│       ├── __init__.py        re-exports the compiled module
│       ├── __init__.pyi       type stubs
│       └── py.typed           marks the package as typed
├── tests/
│   ├── cases/                 test cases, one TOML file each, and tags.toml
│   └── python/                Python tests of the binding
├── bench/
│   └── formulas/              benchmark formula files and their manifest
├── eval/
│   └── corpora/               corpus manifests
├── fuzz/                      cargo-fuzz targets
├── tools/
│   └── render-check/          Node.js package running KaTeX and MathJax
├── xtask/                     project commands: check, bless, bench, eval, tables
│   └── banned-words.txt       the list used by the wording check
└── .github/
    └── workflows/             continuous integration
```

## What belongs where

### The engine crate: `crates/mathconv/`

Everything that converts formulas. It depends on no other crate of the
project, and has as few dependencies as possible: each dependency must
be fast, free of `unsafe` in the parts used, and justified in the
commit that adds it.

- `tree/` defines the math tree and the only code that builds and
  walks it. Readers, rules and writers use this code and add none of
  their own.
- `read/<format>/` holds one reader. A reader has a `parse` step that
  produces its syntax tree and a `lower` step that produces the math
  tree. Code that serves only one reader stays inside it.
- `rewrite/` holds one file per rule. `rewrite/mod.rs` lists the rules
  in order and is the only place that states the order.
- `write/<format>/` holds one writer.
- `tables/` holds the generated tables. Nobody edits them by hand. Each
  starts with a comment naming the command that produces it.
- `lib.rs` holds the public API: the converter, the format and option
  enumerations, and the result. It contains no conversion logic.

### The binding crate: `crates/mathconv-python/`

The Python binding, built with PyO3 for the stable Python ABI (abi3),
so one wheel per platform serves every supported Python version. It
translates between Python objects and engine types and manages the
GIL. It contains no conversion logic. A change in behaviour is a change
in the engine.

### The Python package: `python/mathconv/` and `pyproject.toml`

The importable package. `__init__.py` re-exports the compiled module.
`__init__.pyi` holds the type stubs that editors and type checkers
read; it changes in the same commit as the API it describes.

maturin builds wheels for Linux on x86_64 and aarch64 (glibc and
musl), for macOS on x86_64 and arm64, and for Windows on x86_64, plus a
source distribution for every other platform.

### Tests: `tests/` and `crates/mathconv/tests/`

`tests/cases/` holds the test cases shared by the case runner, the
render check and the benchmark. `tests/python/` tests the binding
through the installed package: argument handling, errors, the result
type, batch calls and the GIL. Unit tests of a Rust module sit in that
module.

### Benchmark, corpora and fuzzing

`bench/formulas/` holds the redistributable formula files of the
benchmark set and a manifest with the source and licence of each.
`eval/corpora/` holds corpus manifests; the corpora themselves stay
outside the repository. `fuzz/` holds the `cargo fuzz` targets; their
working corpora and findings are not committed.

### Tools: `tools/` and `xtask/`

`tools/render-check/` is a small Node.js package with pinned versions
of KaTeX and MathJax. It reads LaTeX formulas and reports each one
that either renderer rejects.

`xtask/` is a Rust program run as `cargo xtask <command>`. It holds the
project's commands:

| Command  | Does |
|----------|------|
| `check`  | runs every check of [Contributing](08-contributing.md#the-checks) |
| `bless`  | rewrites the `expected` fields of the given test cases |
| `bench`  | runs the benchmark and prints formulas per second |
| `eval`   | runs a corpus evaluation and writes a scorecard |
| `tables` | regenerates the tables from the pinned `unicode.xml`; with `--check`, fails if the committed tables differ |

The pinned `unicode.xml` is named in `xtask` by the commit of the W3C
`xml-entities` repository it comes from and by its SHA-256 checksum.
The list of command choices for characters with several commands sits
beside it in `xtask`.
The file itself is downloaded when the tables are generated and is not
committed.

### Continuous integration: `.github/workflows/`

One workflow runs the checks on every push to `main`. One builds and
tests the wheels for every platform. One runs the daily long fuzzing.

### Licence files: `LICENSE` and `NOTICE`

`LICENSE` holds the MIT licence of mathconv. `NOTICE` holds the W3C
Software Notice and License that covers the data derived from
`unicode.xml`: the symbol table, the entity table and the operator
dictionary in `tables/`. It names `unicode.xml` and the W3C
`xml-entities` repository as the source. `NOTICE` and the
generated tables always change together. maturin includes both files in every
wheel and in the source distribution.

## Where new code goes

Put new code in the stage that can state it in its own terms:

1. A rule about the **syntax** of an source format (an entity, a broken
   tag, a prefix) goes in that reader's `parse` step.
2. A rule about **what an element or construct of an source format
   means** (a MathML attribute default, the meaning of `mfenced`) goes
   in that reader's `lower` step.
3. A rule that **normalises structure** and can be stated in terms of
   the math tree alone (pairing fences, recognising function names)
   goes in `rewrite/`, as a rule of its own or as a change to an
   existing rule.
4. A rule about **how one target format spells something** (which
   command, which braces, which spaces) goes in that writer.
5. A **capability the math tree lacks** goes in `tree/`, and every
   reader and writer is updated in the same change.

Prefer the earliest stage that can state the rule in its own terms
and serve every case of it. A normalisation that holds whatever the
source format goes in `rewrite/`, so that every reader benefits.

Code shared by several stages lives in `tree/` when it concerns the
math tree, and in the module of the stage that owns it otherwise. There
are no general-purpose modules such as `utils` or `helpers`: each
function lives with the thing it serves.

The Python binding, the tests and the tools follow the engine. When
the engine's API changes, the binding, the type stubs and the Python
tests change in the same commit.
