# Contributing

## Set up and first change

You need:

- **Rust**, the current stable toolchain, installed with `rustup`;
- **Python** 3.10 or later, with **maturin**, the tool that builds the
  Python package;
- **Node.js**, the current long-term-support release, for the render
  check;
- **Valgrind** for the benchmark gate on Linux, or a Linux container
  runtime such as Docker on other systems.

Get the code, build the package into a virtual environment, install
the render check and run every check:

```sh
git clone https://github.com/viktor-shcherb/mathconv.git
cd mathconv
python3 -m venv .venv
. .venv/bin/activate
pip install maturin
maturin develop
npm ci --prefix tools/render-check
cargo xtask check
```

A good first change is a test case. Pick a behaviour from
[LaTeX style](04-latex-style.md), write its smallest input as a case
file as described in [Testing](07-testing.md#test-cases), run it with
`cargo test --test cases -- <directory>/`, and land it as described
below.

## Tasks

You work on one **task** at a time. A task names an outcome, such as
"pair double vertical bars as fences", and does not name files. You
may change any file the outcome needs, including the math tree, other
readers and writers, the tests and these documents. A task that takes
more than a few days is split.

Each task has its own branch in its own **worktree**, a separate
checkout of the repository that shares its history. Create it outside
the repository directory, from the latest `main`, and name the branch
after the task in lowercase words joined by hyphens:

```sh
git fetch origin
git worktree add ../worktrees/pair-double-bars -b pair-double-bars origin/main
```

Remove the worktree once the task has landed:

```sh
git worktree remove ../worktrees/pair-double-bars
```

## Transform first

mathconv has one way of doing each thing. Before adding code, find the
existing code that should change shape to absorb the new behaviour, and
reshape it. Nobody owns a file, and no code is too central to reshape,
the math tree included.

The task "pair double vertical bars as fences" shows how. The rule that
pairs fences handles pairs of different characters, such as `(` and
`)`; single vertical bars, which open and close with the same
character, have a separate scan. Copying that scan for double bars
would leave two scans to keep in step and invite a third. Instead, the
fence table records an opening and a closing character for each
delimiter, a delimiter whose two characters are equal pairs by
position, and the single-bar scan disappears into the general rule.
Double bars are then one entry in the table.

This gives two commits, and every task that reshapes code does the
same:

1. **Reshape**: "Pair symmetric delimiters through the fence table".
   No output changes, so every test case passes unchanged.
2. **Behaviour**: "Pair double vertical bars as fences". The table
   gains one entry, and test cases show the new output.

There are no aliases, wrappers or deprecation warnings; a rename or
removal is complete in one change, and nothing unused remains.

## Rules for code

- **Rules are about structure.** A conversion rule is stated in terms
  of elements, attributes, nodes and characters. No rule names or
  detects a website, publisher, tool or data source, and a test case's
  origin names only a kind of source and its licence.
- **Every behaviour change has a test case**, minimal and with its
  origin.
- **Every input gets a result.** Code handles every input, including
  broken and hostile input, without a panic, and the output contains no
  raw tag. Checked access (`get`, pattern matching) stands wherever an
  index or a value could be missing.
- **The code is safe Rust.** The engine crate forbids `unsafe`, and the
  binding crate has no `unsafe` blocks of its own.
- **State lives in the workspace or the converter.** There is no global
  state that changes, and the engine starts no threads. Static tables
  never change.
- **The conversion path stays fast.** It uses no regular expressions;
  no memory allocated per node or per character, such as a `Box`, `Vec`
  or `String` for each node; no hash maps, because static sorted tables
  serve every lookup; no formatting machinery such as `format!` in
  loops; no locks, input and output, or logging; and no recursion
  deeper than the depth limit.
- **Code describes the present.** Comments say what the code does and
  which constraint it satisfies. Names say what a thing is, never
  contrasting it with a replaced thing as `new_parser` or `old_writer`
  would. Reasons for a decision go in the commit message.
- **Text is written for people**, in plain words: comments, documents
  and messages alike.

A change that the benchmark gate measures as slower lands only when it
must be slower to be correct, with the explicit approval of the
project owner, who decides the direction of mathconv. Its commit
message states the measured cost, the reason and the approval.

## Adding a rewrite rule, a tag or a format

### A rewrite rule

1. Write the rule as one function in its own file,
   `crates/mathconv/src/rewrite/<rule-name>.rs`.
2. Add it to the list in `rewrite/mod.rs`, after every rule it relies
   on.
3. Mark every token character the rule removes with the rule's name in
   the ledger.
4. Add the tag `rule:<rule-name>` to `tests/cases/tags.toml`, and test
   cases that carry it.
5. Update the documents that describe the behaviour.

### A test tag

1. Add the tag and one line on its meaning to `tests/cases/tags.toml`.
2. If the tag names a new area, create its directory under
   `tests/cases/`, named after the tag with `:` written as `-`.
3. Use the tag in the cases it groups.

### A format

1. Add a reader in `read/<format>/` with its parse and lower steps, or
   a writer in `write/<format>/`.
2. Add the format's variant, with its options, to the reader or writer
   enumeration in `lib.rs`, and its name to the Python binding and the
   type stubs.
3. Add the tag `output:<format>` for a writer, or a tag for the
   reader's parse stage, with test cases.
4. Add the format to [Using mathconv](02-using-mathconv.md#formats-and-options)
   and, for a writer, a style document.

If the format needs something the math tree cannot express, reshape the
tree first, in a commit of its own that updates every reader and
writer.

## Commits

Each commit is one logical step and passes all checks on its own, so
that every commit of `main` can be built and tested.

- The subject is an imperative sentence of at most 72 characters,
  without a final full stop: "Pair double vertical bars as fences".
- A blank line follows.
- The body explains why: the problem, the choice made, and the
  alternatives that lost and why. It is wrapped at 72 characters.

Messages carry no trailers. Author and committer are the contributor,
with their own configured Git name and email.

## The checks

Every change passes all checks before it lands. Run them with:

```sh
cargo xtask check
```

| Check           | What it does |
|-----------------|--------------|
| Format          | `cargo fmt --check` for Rust, and the Python formatter for the package and its tests |
| Lints           | Clippy with every warning an error, under the strict lint set in the workspace manifest; the Python linter and type checker likewise |
| Tests           | unit tests, the test case runner and the Python tests |
| Render check    | KaTeX and MathJax accept every LaTeX output of the test cases |
| Tables          | the generated tables match a fresh run of the generator |
| Wheel           | a wheel is built, installed in a clean Python environment, imported and used for one conversion |
| Fuzz            | each fuzz target runs for two minutes without a finding |
| Benchmark gate  | instruction counts stay within the limits of the [benchmark gate](07-testing.md#the-benchmark-gate) |
| Wording         | no tracked file contains a word listed in `xtask/banned-words.txt` |
| Commit messages | no commit on the branch has a trailer |

The strict lint set denies, among others, `unsafe_code`, `unwrap_used`,
`expect_used`, `panic`, `indexing_slicing`, `todo`, `unimplemented`,
`dbg_macro` and `print_stdout`.

The wording check rejects words that refer to an earlier or later state
of the code or to unfinished work. Lowercase entries in the list match
without regard to case; uppercase entries match exactly as written, so
that names such as the lint `todo` pass. The list file itself is the
only file the check skips. The check also rejects `new` and `old` as
parts of names, such as `new_parser`; the Rust constructor name `new`,
as in `Workspace::new()`, passes.

## Landing

History on `main` is linear: every change lands as a fast-forward on
top of the current `main`, pushed by its contributor. To land a task:

1. Fetch and rebase onto the latest `main`:

   ```sh
   git fetch origin
   git rebase origin/main
   ```

2. Resolve each conflict by finding out what the other change does and
   why, then writing code that delivers both behaviours. When both
   changes reshaped the same code, the result has one shape that serves
   both.
3. Run `cargo xtask check` on the rebased branch.
4. Read the whole branch as a reviewer would, commit by commit, against
   the rules in this document:

   ```sh
   git log -p --reverse origin/main..HEAD
   ```

5. Push it to `main` as a fast-forward:

   ```sh
   git push origin HEAD:main
   ```

   Git refuses the push if `main` has moved; then go back to step 1.

Continuous integration runs the checks again on every commit that
reaches `main`. When `main` fails them, fixing it comes before landing
anything else. The project owner reads changes as they arrive and
raises any problem as an issue or a task.

## Problems outside your task

A problem that your task does not need fixed, such as a wrong output
elsewhere or a confusing comment, stays out of your branch: a fix there
mixes two changes and hides one from review. Report it instead, then
carry on with your task.

The project owner keeps the issue log outside the repository, as one
file per problem, and gives access and its filing instructions to
regular contributors. Without access, open an issue on the GitHub
repository with where the problem is, what you saw, with the input and
output, and why it matters.
