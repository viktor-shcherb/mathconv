//! Project commands, run as `cargo xtask <command>`.

mod bench;
mod check;
mod download;
mod eval;
mod features;
mod formats;
mod fuzz;
mod npm;
mod python;
mod release;
mod render;
mod site;
mod size;
mod tables;
mod throughput;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

type Error = Box<dyn std::error::Error>;

const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  check            run every check a change must pass
  render           check the LaTeX outputs with KaTeX and MathJax
  bless <path>...  rewrite the `expected` fields of the given test cases
  eval [--check | --verify-cache | --split <dev|test> | --corpus <path>] [--report]
                   evaluate the pinned evaluation sample and write the
                   coverage tables of the README; with --check, fail if the
                   tables differ; with --verify-cache, render a random
                   sample of the cached renderer answers again and fail on
                   any difference; with --split, print the scorecard of a
                   whole split of the corpus; with --corpus, print the
                   scorecard of a local corpus file or of the .jsonl and
                   .jsonl.gz files of a directory; with --report, also write
                   target/eval/report.html, which shows the outputs that look
                   different from their reference
  bench            measure conversion speed on the benchmark formulas
  gate [--base <rev>]
                   fail if the tree runs more instructions than its base commit,
                   or, since the last release, than that release
  features         lint and test the engine built with each reader and writer
                   pair alone, and with every format
  fuzz [--seconds <n>] [--max-len <bytes>] [--replay-bytes <bytes>]
       [parse_and_convert | structured]
                   run the fuzz targets, each for n seconds (default 60),
                   parse_and_convert with inputs of up to the given
                   length (default 131072), starting from the smallest
                   corpus inputs up to the replay bytes when given; fails
                   on a finding and prints its reproducer
  throughput [--runs <n>] [--python <interpreter>] [--node <package>]
             [--runner <label>] [--output <file>] [--summary <file>]
                   measure the formulas converted per second by the Rust
                   core, with --python by the wheel installed for that
                   interpreter, and with --node by the npm package in that
                   directory under Node.js; writes a JSON file (default
                   target/throughput.json) and appends a Markdown table to
                   the summary file
  throughput --readme
                   write the speed sentence of the README from
                   bench/throughput.json
  size [--output <file>] [--summary <file>]
                   measure what each reader and writer adds to the stripped
                   native code and to the gzipped WebAssembly module; writes
                   a JSON file (default target/size.json) and appends a
                   Markdown table to the summary file
  size --docs      write the size table of the internals documentation from
                   bench/size.json
  npm [--release <tag>]
                   build the npm package into target/npm, pack it and run its
                   tests; with --release, print the npm version of the release
                   that the tag names and the dist-tag it is published under
  formats [--check]
                   write the formats and options of the options guide and of
                   the TypeScript declarations from the engine; with --check,
                   fail if they differ
  tables [--check] regenerate the tables from the pinned unicode.xml;
                   with --check, fail if the committed tables differ
  site [--working-tree] [--serve [port]]
                   build the website into target/site, with the npm package
                   built against the engine of the release that
                   site/engine-release names; with --working-tree, against
                   the engine of the working tree instead; with --serve, serve
                   it locally (default port 8000)";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = match arguments.split_first() {
        Some((command, rest)) => match (command.as_str(), rest) {
            ("check", []) => check::run(),
            ("render", []) => render::check(),
            ("bless", paths) if !paths.is_empty() => bless(paths),
            ("eval", arguments) => evaluate(arguments),
            ("bench", []) => bench::report(),
            ("gate", []) => bench::gate(None),
            ("gate", [flag, revision]) if flag == "--base" => bench::gate(Some(revision)),
            ("release", arguments) => release::run(arguments),
            ("features", []) => features::run_all(),
            ("fuzz", arguments) => fuzz::run(arguments),
            ("size", arguments) => size::run(arguments),
            ("npm", arguments) => npm::run(arguments),
            ("throughput", arguments) => throughput::run(arguments),
            ("site", arguments) => site::run(arguments),
            ("formats", []) => formats::run(false),
            ("formats", [flag]) if flag == "--check" => formats::run(true),
            ("tables", []) => tables::run(false),
            ("tables", [flag]) if flag == "--check" => tables::run(true),
            _ => Err(USAGE.into()),
        },
        None => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// `cargo xtask eval` with its flags.
fn evaluate(arguments: &[String]) -> Result<(), Error> {
    let report = arguments.iter().any(|argument| argument == "--report");
    let arguments: Vec<&str> = arguments
        .iter()
        .map(String::as_str)
        .filter(|argument| *argument != "--report")
        .collect();
    let mode = match arguments[..] {
        [] => eval::Mode::Update,
        ["--check"] if !report => eval::Mode::Check,
        ["--verify-cache"] if !report => return eval::verify_cache(),
        ["--split", name] => match eval::Split::named(name) {
            Some(split) => eval::Mode::Split(split),
            None => return Err(format!("unknown split `{name}`; use dev or test").into()),
        },
        ["--corpus", path] => eval::Mode::Local(PathBuf::from(path)),
        _ => return Err(USAGE.into()),
    };
    eval::run(&mode, report)
}

/// The root of the repository.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Runs a command in the repository root and fails unless it succeeds.
fn run(program: &str, arguments: &[&str]) -> Result<(), Error> {
    let status = Command::new(program)
        .args(arguments)
        .current_dir(root())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{program} {}` failed", arguments.join(" ")).into())
    }
}

/// Replaces the text between two marker comments of a generated part of
/// a document, such as the coverage table of the README.
fn replace_marked(text: &str, start: &str, end: &str, content: &str) -> Result<String, Error> {
    let from = text
        .find(start)
        .ok_or_else(|| format!("the document has no `{start}` marker"))?
        + start.len();
    let to = text
        .get(from..)
        .and_then(|rest| rest.find(end))
        .ok_or_else(|| format!("the document has no `{end}` marker after `{start}`"))?
        + from;
    Ok(format!(
        "{}{content}{}",
        text.get(..from).unwrap_or_default(),
        text.get(to..).unwrap_or_default()
    ))
}

/// Rewrites the `expected` fields of the cases under the given paths.
/// The case runner does the rewriting when `MATHCONV_BLESS` is set; the
/// paths become its filters.
fn bless(paths: &[String]) -> Result<(), Error> {
    let cases = root().join("tests/cases");
    let mut filters = Vec::new();
    for path in paths {
        let absolute = std::path::absolute(path)?;
        let relative = absolute
            .strip_prefix(&cases)
            .map_err(|_| format!("{path} is not inside tests/cases"))?;
        let filter = relative.to_string_lossy().replace('\\', "/");
        filters.push(filter.strip_suffix(".toml").unwrap_or(&filter).to_owned());
    }
    let status = Command::new("cargo")
        .args([
            "test",
            "--quiet",
            "--package",
            "mathconv-cases",
            "--test",
            "cases",
            "--",
        ])
        .args(&filters)
        .env("MATHCONV_BLESS", "1")
        .current_dir(root())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err("blessing failed; the case runner reports why".into())
    }
}
