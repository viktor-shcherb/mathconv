# Contributing to mathconv

Thank you for your interest in mathconv. Bug reports, test cases and
code changes are all welcome. This guide covers reporting problems,
setting up a development environment and what maintainers look for in
a change.

The documentation in `docs/` has a guide for users and an internals
section that describes how mathconv works. Reading
[Concepts](docs/guide/10-concepts.md), the style pages of the guide and
then the internals pages in the order of the
[documentation index](docs/README.md) is the quickest way into the
code.

## Ways to contribute

### Reporting a wrong conversion

Open an issue with the
[wrong-conversion form](https://github.com/viktor-shcherb/mathconv/issues/new/choose).
A report is most useful when it includes:

- the input, exactly as you passed it to mathconv;
- the output you got;
- the output you expected, or what is wrong with the output you got;
- the mathconv version, from `pip show mathconv` or `npm ls @mathconv/mathconv`;
- the options you used, if any.

If possible, reduce the input to the smallest formula that still shows
the problem, since a minimal input points directly at the faulty rule.
The source of the formula is optional, because the fix depends only on
its structure.

### Reporting a security problem

Crashes, hangs, excessive memory use and similar problems that an input
can trigger are reported privately, as the
[security policy](SECURITY.md) describes. Please do not open a public
issue for them.

### Proposing a change

For a change in behaviour, such as a different LaTeX form for some
construct, open an issue first and describe the input, the output you
propose and why it is better. The rules in
[LaTeX output style](docs/guide/11-latex-style.md), [Text output](docs/guide/12-text-output.md)
and [MathML output](docs/guide/13-mathml-output.md) fit together, so agreeing on the rule before writing code saves you
work. A small fix, such as an output that clearly breaks a documented
rule, can go straight to a pull request.

### Adding test cases

A **test case** is a small file with one input and the exact output
expected for it, described in [Testing](docs/internals/03-testing.md#test-cases).
A test case that pins a documented behaviour is a good first
contribution: it needs no knowledge of the engine, and it protects the
behaviour from later changes.

### Questions and contact

Questions about using mathconv or about a planned change are welcome as
issues. For anything you would rather not discuss in public, write to
[hello@mathconv.dev](mailto:hello@mathconv.dev). Requests to remove
corpus formulas and other rights or licensing matters go to
[legal@mathconv.dev](mailto:legal@mathconv.dev).
Be respectful in issues and reviews; report conduct problems to
[hello@mathconv.dev](mailto:hello@mathconv.dev).

## Development setup

You need:

- [Git](https://git-scm.com/);
- the current stable Rust toolchain, installed with
  [rustup](https://rustup.rs/);
- [uv](https://docs.astral.sh/uv/), which builds the Python package and
  runs the Python tools in isolated environments, so nothing is
  installed into your system Python;
- [Node.js](https://nodejs.org/), the current LTS release, which runs
  the render check and the tests of the npm package. Install it with your package manager, for example
  `brew install node`;
- for the npm package and the website, the WebAssembly target of Rust
  and **wasm-bindgen**, which generates the JavaScript glue of the
  WebAssembly module, at the version that `Cargo.lock` pins
  (`cargo xtask npm` names it when it differs):

  ```sh
  rustup target add wasm32-unknown-unknown
  cargo install wasm-bindgen-cli --version 0.2.130 --locked
  ```

  The website runs the engine of a release and shows the documentation
  of every release, so the check needs the release tags in your clone;
  `git fetch upstream --tags` brings them. While you work on the site,
  `cargo xtask site --working-tree --serve` builds it with the engine of
  your working tree, renders only the documentation of the release that
  `site/engine-release` names and of your working tree, and serves it
  locally.

- optionally, [binaryen](https://github.com/WebAssembly/binaryen),
  for example with `brew install binaryen`. The package build optimises
  the WebAssembly module for size with its `wasm-opt`, and without it
  says so and leaves the module unoptimised;

- to run the fuzz targets, a nightly Rust toolchain and
  [cargo-fuzz](https://rust-fuzz.github.io/book/cargo-fuzz.html), which
  work on Linux and macOS:

  ```sh
  rustup toolchain install nightly --profile minimal
  cargo install cargo-fuzz --locked
  ```

Fork the repository on GitHub, then clone your fork, install the render
check's packages and run every check:

```sh
git clone https://github.com/<your-user-name>/mathconv.git
cd mathconv
npm ci --prefix tools/render-check
cargo xtask check
```

`cargo xtask <command>` runs the project commands in `xtask/`, listed
in [Project layout](docs/internals/02-project-layout.md#the-tree). The first run
builds the workspace and takes a few minutes; later runs are faster.

The benchmark gate counts instructions with Valgrind's Cachegrind,
which runs on Linux. On Linux, install Valgrind with your package
manager, such as `sudo apt-get install valgrind`, to run the gate as
continuous integration does. On other systems `cargo xtask gate`
compares wall-clock times and only warns, and the gate in continuous
integration decides.

The check builds the wheel into `target/wheel`. To try your build from
Python, start an interpreter with that wheel installed in a throwaway
environment:

```sh
uv run --no-project --with target/wheel/mathconv-*.whl python
```

## Making a change

1. Create a branch from the latest `dev`, named after what it does,
   such as `pair-double-bars`. The branch `dev` collects every change;
   `main` holds the latest release. Add the main repository as the
   `upstream` remote once, then branch from it:

   ```sh
   git remote add upstream https://github.com/viktor-shcherb/mathconv.git
   git fetch upstream
   git switch -c pair-double-bars upstream/dev
   ```

2. Keep the change focused on one thing. A pull request that does one
   thing is quicker to review, and a problem you notice on the way is
   easier to discuss as an issue of its own.
3. Add or update test cases for every behaviour you change.
4. If users of the library notice the change, add a
   [change fragment](#add-a-change-fragment).
5. Run the checks before you open the pull request:

   ```sh
   cargo xtask check
   ```

   While you work, you can run only some test cases by filtering them
   by path:

   ```sh
   cargo test --test cases -- fraction/
   ```

6. Open the pull request against `dev`.

### The checks

The checks are the same on your machine and in continuous integration,
which runs them on every pull request and on every commit of `dev` and
`main`.

| Check            | What it does |
|------------------|------------|
| Format           | `cargo fmt --check` for Rust, and the Python formatter for the package and its tests |
| Lints            | Clippy with every warning an error, under the strict lint set in the workspace manifest; the Python linter and type checker likewise |
| Tests            | unit tests, the test case runner, the allocation check and the Python tests |
| Change fragments | every file in `changes/` has a valid name and some text |
| Tables           | the generated tables match a fresh run of the generator |
| Formats          | the formats sentence and the table of options of the options guide, and the format and option types of the TypeScript declarations, match the engine's declaration of the formats |
| Coverage         | the coverage tables in the README, one for each output format, match a fresh evaluation of the pinned evaluation sample; a change that alters them regenerates them with `cargo xtask eval` |
| Speed            | the speed sentence of the README matches `bench/throughput.json`, the committed [throughput measurement](docs/internals/04-benchmarks.md#throughput) |
| Size             | the size table of the benchmarks page matches `bench/size.json`, the committed [size measurement](docs/internals/04-benchmarks.md#size); continuous integration also measures the size of each reader and writer |
| Feature builds   | `cargo xtask features`: the engine passes its lints and tests built with each reader and writer pair alone and with every format; continuous integration runs it, and `cargo xtask check` leaves it out |
| Render check     | KaTeX and MathJax accept every LaTeX output of the test cases |
| Wheel            | a wheel is built, installed in a clean Python environment, imported and used for one conversion |
| npm package      | `cargo xtask npm`: the npm package is built and packed, and its tests and the check of its TypeScript declarations run against the installed tarball |
| Site             | `cargo xtask site`: the npm package is built against the engine of the release the website runs, converts the formulas the pages show under Node.js, and the website is generated, with every internal link checked |
| Fuzz             | `cargo xtask fuzz`: each fuzz target runs for a bounded time without a finding; continuous integration runs it for two minutes per target, and `cargo xtask check` leaves it out |
| Benchmark gate   | `cargo xtask gate`: instruction counts of the formulas whose output is unchanged stay within the limits of the [benchmark gate](docs/internals/04-benchmarks.md#the-benchmark-gate), against the base commit and against the last release; formulas whose output changes are reported |
| Benchmarks       | the Python benchmarks of `bench/python` run once against the built wheel; the `codspeed` workflow also builds and runs the Rust benchmarks and uploads both to [CodSpeed](docs/internals/04-benchmarks.md#continuous-benchmarking) |

The strict lint set denies, among others, `unsafe_code`, `unwrap_used`,
`expect_used`, `panic`, `indexing_slicing`, `todo`, `unimplemented`,
`dbg_macro` and `print_stdout`.

## Design principles

Each of these principles keeps the converter predictable, fast or easy
to change.

**Conversion rules are about structure.** A rule is stated in terms of
elements, attributes, nodes and characters, and never names or detects
a website, publisher, tool or data source. The same structure then
gets the same output wherever it comes from, which is what makes the
output canonical. For the same reason, the `origin` of a test case
names only the kind of source and its licence.

**Every behaviour change comes with a minimal test case.** The case
holds the smallest input that shows the behaviour, so it says exactly
what it tests and fails for one reason.

**Reshape existing code rather than add a parallel path.** mathconv has
one way of doing each thing, so that no two paths have to be kept in
step. Before adding code, look for the existing code that should change
shape to absorb the behaviour you need; no code is too central to
reshape, the math tree included. For example, the rule that pairs
fences handles pairs of different characters, such as `(` and `)`,
while single vertical bars have a scan of their own. To pair double
bars, copying that scan would leave two scans to maintain. Instead,
the fence table records an opening and a closing character for each
delimiter, a delimiter whose two characters are equal pairs by
position, and double bars become one entry in the table. Such a change
reads best as two commits: one that reshapes the code without changing
any output, then one that adds the behaviour and its test cases.

**A rename is complete in one change.** mathconv has no stable release,
so there are no compatibility aliases, wrappers or deprecation
warnings: a rename or removal updates every use at once and leaves
nothing unused behind.

**Every input gets a result.** The engine handles every input,
including broken and hostile input, without panicking, because one bad
formula must never stop a batch of millions. Checked access (`get`, pattern matching) stands
wherever an index or a value could be missing. The output never
contains a raw tag, so it is safe to place in a web page.

**The engine is safe Rust.** The engine crate forbids `unsafe`, so the
compiler guarantees memory safety on untrusted input.

**State lives in the workspace or the converter.** There is no mutable
global state, and the engine spawns no threads, so callers can run
conversions on any threads they like. Static tables never change.

**The conversion path stays fast.** mathconv converts large collections
of formulas, so the code that runs for every formula uses none of:

- regular expressions;
- memory allocated per node or per character, such as a `Box`, `Vec` or
  `String` for each node;
- hash maps, because static sorted tables serve every lookup;
- formatting machinery such as `format!` in loops;
- locks, input and output, or logging;
- recursion deeper than the depth limit.

A change that the benchmark gate measures as slower is accepted only
when it must be slower to be correct. Its pull request states the
measured cost and the reason.

**Comments explain what the code does and why it must be so.** A
reader of the code sees what it does and the constraint that shaped
it. The reasons for a choice between alternatives go in the commit
message.

## Commits and pull requests

Each commit is one logical step and passes the checks on its own, so
that every commit of `dev` builds and can be tested. A commit message
has:

- a subject: an imperative sentence of at most 72 characters, without a
  final full stop, such as "Pair double vertical bars as fences";
- a blank line;
- a body that explains why: the problem, the choice made, and the
  alternatives considered. It is wrapped at 72 characters.

A commit that fixes a GitHub issue ends its body with the line
`Fixes #<number>`. GitHub closes the issue when that commit reaches the
default branch, `main`, which happens when the release that contains it
is cut. A pull request into `dev` does not close the issue by itself, so
the issue stays open until the fix is released.

The pull request description says what changed and why, which test
cases were added or changed, and which checks you ran. The pull
request template has a place for each.

The history of `dev` is kept linear, which makes it easy to read and
to search with `git bisect`. Maintainers merge a pull request by
rebasing it onto `dev`, or by squashing it into one commit when its
steps read better together, so you do not need to update your branch
for every change that lands before yours. `main` moves only when a
maintainer publishes a release, as [Releasing](RELEASING.md) describes.

## Recipes

### Add a change fragment

The release notes of each version are assembled from small files in
`changes/`, one per change, so that contributors working in parallel
never edit the same file. Add a fragment when users of the library
would notice the change: a new conversion, different output, a fixed
error, a faster conversion, a removed feature. A change that users
cannot see, such as reshaping code or adding tests, needs none.

1. Create `changes/<slug>.<category>.md`. The slug is a few lowercase
   words joined by hyphens that name the change. The category is
   `added`, `changed`, `fixed`, `performance` or `removed`.
2. Write one or two sentences, addressed to users of the library, that
   say what is different for them.

For example, `changes/double-bars.added.md`:

```markdown
Double vertical bars `‖…‖` pair as a fence, so a norm comes out as
`\|x\|`.
```

`cargo xtask check` confirms that each fragment is named correctly and
is not empty. A maintainer moves the fragments into `CHANGELOG.md` when
a release is cut.

### Add a test case

1. Find the behaviour in [LaTeX output style](docs/guide/11-latex-style.md),
   [Text output](docs/guide/12-text-output.md) or
   [MathML output](docs/guide/13-mathml-output.md).
2. Write its smallest input as a case file in the directory of its
   area, as described in [Testing](docs/internals/03-testing.md#test-cases).
3. Run it with `cargo test --test cases -- <directory>/`.

### Add a test tag

1. Add the tag and one line on its meaning to `tests/cases/tags.toml`.
2. If the tag names an area that has no directory, create one under
   `tests/cases/`, named after the tag with `:` written as `-`.
3. Use the tag in the cases it groups.

### Add a rewrite rule

1. Check in [Project layout](docs/internals/02-project-layout.md#where-new-code-goes)
   that the rewrite stage is the right place for the rule.
2. Write the rule in its own file,
   `crates/mathconv/src/rewrite/<rule_name>.rs`, as a `Rule`: its
   reach, `Node` when it looks only at the node it visits and `Row`
   when it reads the other items of a row; the features of the tree
   of which a tree must have one for the rule to change it; a check
   whether it may change a node, which must not miss a node it changes;
   and a hook that tells the walker, node by node, to keep, drop,
   replace, unwrap, join or enclose. The walker groups the rules into
   passes by their reach, so a `Node` rule next to other `Node` rules
   adds no pass. When no feature in `tree/features.rs` marks the trees
   the rule changes, add one there; the tests fail when a rule would
   change a tree that lacks its features.
3. Add it to the list in `rewrite/mod.rs`, after every rule it relies
   on.
4. When the rule changes the text of a node it keeps, mark the removed
   characters with the rule's name in the ledger described in
   [Testing](docs/internals/03-testing.md#conversion-checks); the walker marks
   the characters of dropped nodes.
5. Add the tag `rule:<rule-name>` to `tests/cases/tags.toml`, and test
   cases that carry it.
6. Update the documents that describe the behaviour.

### Add a format

1. Declare the format in `crates/mathconv/src/formats.rs`, with its
   options and its Cargo feature, and add the feature to the engine's
   manifest.
2. Add a reader in `read/<format>/` that implements `Reader`, or a
   writer in `write/<format>/` that implements `Emitter`.
3. Add the tag `output:<format>` for a writer, or a tag for the
   reader's parse stage, with test cases.
4. Run `cargo xtask formats` to list the format and its options in
   [Conversion options](docs/guide/04-options.md#formats) and the
   TypeScript declarations, and, for a writer, add a style page to the
   guide.

[Adding a reader or a writer](docs/internals/05-adding-a-format.md)
has the details: the shared tables and scanner, the scope of rewrite
rules, the feature and size checks, and the website page.

If the format needs something the math tree cannot express, reshape the
tree first, in a commit of its own that updates every reader and
writer, as [Architecture](docs/internals/01-architecture.md#the-pipeline)
explains.

## Licence

mathconv is published under the [MIT licence](LICENSE). By contributing,
you agree that your contribution is published under the same licence.
