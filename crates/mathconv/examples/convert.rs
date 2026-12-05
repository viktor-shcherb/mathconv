//! Converts formulas, one per line of standard input, and writes each
//! output on a line of standard output.
//!
//! ```sh
//! cargo run --example convert -- [<source> [<target>]] < formulas.txt
//! ```
//!
//! The formats default to the first source and target of the build.
//! `cargo xtask size` measures the engine as this program links it.

use std::io::{BufRead, Write};
use std::process::ExitCode;

use mathconv::{Converter, Source, Target, Workspace};

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let source = arguments
        .next()
        .unwrap_or_else(|| Source::default().name().to_owned());
    let target = arguments
        .next()
        .unwrap_or_else(|| Target::default().name().to_owned());
    let converter = match Converter::from_names(&source, &target, []) {
        Ok(converter) => converter,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "{error}");
            return ExitCode::FAILURE;
        }
    };
    let mut workspace = Workspace::new();
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else {
            return ExitCode::FAILURE;
        };
        let output = converter.convert(&line, &mut workspace).output;
        if writeln!(out, "{output}").is_err() {
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
