# Contributing

Many people work on mathconv at the same time. The rules in this
document keep their work from colliding and keep `main` correct at
every commit.

Two roles appear below. The **project owner** decides the direction of
mathconv. The **project manager** hands out tasks and keeps the issue
log described at the end of this document.

## Tasks

You work on one **task** at a time. A task names an outcome: a
behaviour to deliver, such as "pair double vertical bars as fences" or
"write tables of equations as `aligned`". It does not name files. You
may change any file the outcome needs, including the math tree, other
readers and writers, the tests and these documents.

Tasks are small. A task that takes more than a few days is split.
Small tasks keep each branch close to `main`, so rebasing stays easy.

## Starting a task

Each task has its own branch in its own **worktree**: a separate
checkout of the repository that shares its history. Worktrees let you
keep several tasks apart without stashing or switching branches.

Create the worktree from the latest `main`. Keep worktrees outside the
repository directory; the project manager tells you where.

```sh
git fetch origin
git worktree add <worktrees>/<task-name> -b <task-name> origin/main
cd <worktrees>/<task-name>
```

Name the branch after the task, in lowercase words joined by hyphens:
`pair-double-bars`, `equations-as-aligned`. Branch names say what the
task does and nothing else.

When the task has landed, remove the worktree:

```sh
git worktree remove <worktrees>/<task-name>
```

## Transform, do not add

Before adding anything, ask which existing code should change shape
to absorb the new behaviour. mathconv keeps exactly one way of doing
each thing:

- one path through the code for each behaviour, with no second path
  beside an existing one;
- one helper for each job, with no near-copies;
- no flags, switches or special cases attached to code to make it
  behave differently in one situation.

When the existing shape does not fit, change the shape. Refactoring is
a normal part of every task. Nobody owns a file, and no code is too
central to reshape, the math tree included.

### A worked example

The task: pair double vertical bars `‖ … ‖` as fences.

The rewrite rule that pairs fences handles pairs of different opening
and closing characters, such as `(` and `)`. Single vertical bars are
paired by a separate scan, because the same character opens and
closes.

The adding approach writes a third scan for double bars, a copy of the
single-bar scan with the character changed. The code then holds two
scans that must be kept in step, and the next symmetric delimiter
needs a fourth.

The transforming approach reshapes the rule first: the pairing table
records, for each delimiter, its opening character and its closing
character, and a delimiter whose two characters are equal is paired
by position. The single-bar scan disappears into the general rule.
With that shape in place, double bars are one entry in the table.

This gives two commits:

1. **Reshape.** "Pair symmetric delimiters through the fence table".
   No output changes, so every test case passes unchanged.
2. **Behaviour.** "Pair double vertical bars as fences". The table
   gains one entry, and test cases show the new output.

### A reshaping change and a behaviour change are separate commits

A commit that reshapes code changes no output. A commit that changes
output does only that. A reviewer then checks the first by seeing that
no test case changed, and reads the second as a small, clear change.

## Nothing is kept for compatibility

Before its first stable version, mathconv keeps nothing for
compatibility. When you rename something, rename every use in the same change.
When you remove something, remove it completely. Keep no aliases, no
compatibility wrappers, no deprecation warnings and no unused names.

## Rules for code

- **Rules are about structure.** A conversion rule is stated in terms
  of the structure of the formula: elements, attributes, nodes and
  characters. No rule names a website, publisher, tool or data source,
  and no rule detects one. Test cases follow the same rule: their
  origin names only a kind of source and its licence.
- **Every behaviour change has a test case.** The case is minimal and
  records its origin, as described in [Testing](04-testing.md).
- **Never panic, never emit raw tags.** Code handles every input,
  including broken and hostile input. Use checked access (`get`,
  pattern matching) where an index or a value could be missing.
- **No `unsafe`.** The engine crate forbids it, and the binding crate
  contains no `unsafe` blocks of its own.
- **No global state and no threads.** Data that changes belongs to the
  workspace or the converter. Static tables never change.
- **Nothing slow on the conversion path.** The list in
  [How conversion works](02-how-conversion-works.md#performance)
  applies to every change: no regular expressions, no allocation per
  node, no hash maps, no unbounded recursion.
- **Describe only the present.** Comments say what the code does and
  which constraint it satisfies. They do not say what the code did
  before, what was tried, what comes later, or who asked for it. Names
  do not contrast with a replaced thing, as `new_parser` or
  `old_writer` would. Reasons for a decision go in the commit message.
- **Write for people.** Comments, documents and messages are written
  for a human reader, in plain words.

## Commits

Each commit is one logical step and passes all checks on its own, so
that any commit of `main` can be built and tested.

A commit message has a subject line and a body:

- The subject is an imperative sentence of at most 72 characters,
  without a final full stop: "Pair double vertical bars as fences".
- A blank line follows.
- The body explains why: the problem, the choice made, and the
  alternatives that lost and why. Wrap it at 72 characters.

Commits are authored with your own configured Git name and email.
Messages contain no trailers of any kind, such as `Co-authored-by:`,
and no line that credits a tool for the work. The same holds for
branch names, code and documents: they mention no tools that helped
write them.

## Keeping up with `main` and landing

History on `main` is linear: every change lands as a fast-forward on
top of the current `main`. There are no pull requests and no merge
commits. You land your own task by pushing it to `main`.

To land a task:

1. Fetch and rebase onto the latest `main`:

   ```sh
   git fetch origin
   git rebase origin/main
   ```

2. Resolve each conflict by understanding both sides. Find out what
   the other change does and why, then write the code that delivers
   both behaviours. Dropping the other side's behaviour is never a
   resolution. When both changes reshaped the same code, the result
   has one shape that serves both.
3. Run the full checks on the rebased branch. Earlier check results
   say nothing about the rebased code.
4. Review the whole branch yourself, as described under
   [Review](#review).
5. Push it to `main` as a fast-forward:

   ```sh
   git push origin HEAD:main
   ```

   Git refuses the push if `main` has moved in the meantime. Then go
   back to step 1.

Continuous integration runs the checks again on every commit that
reaches `main`. It is the backstop for anything the local run missed.
When `main` is red, fixing it comes before landing anything else.

## The checks

Every change passes all of these before it lands. Run them locally
with:

```sh
cargo xtask check
```

The same checks run in continuous integration on every push to `main`.

| Check | What it does |
|-------|--------------|
| Format | `cargo fmt --check` for Rust, and the Python formatter for the package and its tests |
| Lints | Clippy with every warning treated as an error, under the strict lint set in the workspace manifest; the same for the Python linter and type checker |
| Tests | unit tests, the test case runner, and the Python tests |
| Render check | KaTeX and MathJax accept every LaTeX output of the test cases |
| Tables | the generated tables match a fresh run of the generator |
| Wheel | a wheel is built, installed in a clean Python environment, imported, and used for one conversion |
| Fuzz | each fuzz target runs for two minutes without a finding |
| Benchmark gate | instruction counts stay within the limits in [Testing](04-testing.md#the-benchmark-gate) |
| Wording | no tracked file contains wording that places the code in time, as listed in `xtask/banned-words.txt` |
| Commit messages | no commit on the branch has a trailer or a line crediting a tool |

The strict lint set denies, among others: `unsafe_code`, `unwrap_used`,
`expect_used`, `panic`, `indexing_slicing`, `todo`, `unimplemented`,
`dbg_macro` and `print_stdout`.

The wording check looks for the words and phrases listed in
`xtask/banned-words.txt`: words that refer to an earlier state of the
code, to a later one, or to work left unfinished. Words are matched
without regard to case, except the uppercase markers in the list,
which are matched exactly as written, so that names such as the lint
`todo` pass. The list file itself is the only file the check skips.

The check also rejects "new" and "old" as parts of names that contrast
with a replaced thing, such as `new_parser` or `old_writer`. The Rust
constructor name `new`, as in `Workspace::new()`, is allowed.

## Review

Before you push, read your whole branch as a reviewer would, commit by
commit:

```sh
git log -p --reverse origin/main..HEAD
```

The project owner reads changes as they arrive on `main` and raises
any problem as an issue or a task. Check that:

- the change delivers the task's outcome, and test cases show it;
- each test case is minimal and records its origin;
- existing code was reshaped where that was the right move, and
  nothing was added beside it: no second path, no near-copy, no flag;
- reshaping and behaviour changes are in separate commits, and the
  reshaping commits change no output;
- every rule is stated in terms of structure;
- conflicts were resolved so that both sides' behaviour survives;
- comments and documents describe only the present, and the documents
  still match the code;
- names are clear and nothing unused remains;
- commit messages explain why, and a change that the benchmark gate
  measures as slower states its cost, its reason and the project
  owner's approval.

## Problems outside your task

While working on a task you may notice a problem that the task does
not need fixed: a wrong output elsewhere, a confusing comment, a slow
function. Do not fix it in your task branch. A fix there mixes two
changes, hides one of them from review, and causes conflicts for
whoever works on that code.

Record it in the **issue log** instead, then carry on with your task.
The issue log is a directory of files kept outside the repository by
the project manager, who tells you where it is. Its README explains
how to file an issue. In short:

1. Search the existing issues, including dismissed ones. If the
   problem is there, stop.
2. Copy the template to a file named after the current UTC time and a
   short description, such as
   `20261202T143005Z-fence-pairing-ignores-brackets.md`.
3. Fill in where the problem is, what you saw, why it matters, what
   might fix it, and the task you were working on.

The project manager decides what happens next: the issue becomes a
task for someone, or it is dismissed with a reason. Dismissed issues
stay in the log so that nobody raises them again.
