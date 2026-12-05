//! `cargo xtask check`: every check a change must pass, one step each.

use crate::{
    Error, eval, formats, npm, python, release, render, run as run_command, site, size, tables,
    throughput,
};

type Step = fn() -> Result<(), Error>;

/// The checks, in the order they run. A check is one entry here.
const STEPS: &[(&str, Step)] = &[
    ("format", format),
    ("lints", lints),
    ("tests", tests),
    ("python lints", python::lints),
    ("wheel", python::wheel),
    ("render", render::check),
    ("change fragments", release::check_fragments),
    ("tables", || tables::run(true)),
    ("formats", || formats::run(true)),
    ("coverage", || eval::run(&eval::Mode::Check, false)),
    ("speed", throughput::check_readme),
    ("size", size::check_docs),
    ("npm package", npm::check),
    ("site", || site::build(site::Choice::Pinned).map(|_| ())),
];

/// Runs every step and reports each failure; fails if any step failed.
pub fn run() -> Result<(), Error> {
    let mut failed = Vec::new();
    for (name, step) in STEPS {
        eprintln!("check: {name}");
        if let Err(error) = step() {
            eprintln!("check: {name} failed: {error}");
            failed.push(*name);
        }
    }
    if failed.is_empty() {
        eprintln!("check: all passed");
        Ok(())
    } else {
        Err(format!("failed checks: {}", failed.join(", ")).into())
    }
}

fn format() -> Result<(), Error> {
    run_command("cargo", &["fmt", "--all", "--check"])
}

fn lints() -> Result<(), Error> {
    run_command(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--quiet",
            "--",
            "--deny",
            "warnings",
        ],
    )
}

fn tests() -> Result<(), Error> {
    run_command("cargo", &["test", "--workspace", "--quiet"])
}
