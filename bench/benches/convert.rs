//! Benchmarks of the conversion of the benchmark set, which the
//! `codspeed` workflow measures on every pull request.
//!
//! Each benchmark converts every formula of one file of
//! `bench/formulas/` with one pair, as one pass of `cargo xtask bench`
//! does. The workspace is reused and warmed up by a first pass outside
//! the measurement, the way the Python package converts formulas.
//!
//! ```sh
//! cargo bench --package mathconv-bench --bench convert
//! ```

#![allow(
    clippy::expect_used,
    reason = "a benchmark that cannot load its formulas has nothing to measure"
)]

use std::path::Path;

use divan::{Bencher, black_box};
use mathconv::Workspace;
use mathconv_bench::{FormulaFile, Pair, load, pairs};

/// The files of the benchmark set, without their `.txt` extension.
const FILES: &[&str] = &[
    "tokens-small",
    "scripts",
    "rows",
    "tables",
    "content",
    "large",
    "malformed",
    "pathological",
];

fn main() {
    divan::main();
}

#[divan::bench(args = FILES)]
fn mathml_latex(bencher: Bencher, file: &str) {
    convert(bencher, file, "mathml-latex");
}

#[divan::bench(args = FILES)]
fn mathml_text(bencher: Bencher, file: &str) {
    convert(bencher, file, "mathml-text");
}

fn convert(bencher: Bencher, file: &str, pair: &str) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("formulas");
    let file_name = format!("{file}.txt");
    let file = load(&directory)
        .expect("the benchmark set loads")
        .into_iter()
        .find(|candidate| candidate.name == file_name)
        .expect("the benchmark file exists");
    let pair = pairs()
        .expect("the pairs can be made")
        .into_iter()
        .find(|candidate| candidate.name == pair)
        .expect("the pair exists");
    let mut workspace = Workspace::new();
    convert_pass(&file, &pair, &mut workspace);
    bencher.bench_local(|| convert_pass(&file, &pair, &mut workspace));
}

fn convert_pass(file: &FormulaFile, pair: &Pair, workspace: &mut Workspace) {
    for formula in &file.formulas {
        black_box(
            pair.converter
                .convert(black_box(formula), workspace)
                .output
                .len(),
        );
    }
}
