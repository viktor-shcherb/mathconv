//! Benchmarks of the engine, run by `cargo bench` and, in continuous
//! integration, by `cargo codspeed build` and `cargo codspeed run`.
//!
//! `convert_file` converts a whole file of the benchmark set with a
//! workspace that earlier conversions have already grown, for each file
//! and each pair of formats, so that a regression is located to a kind
//! of input. The other benchmarks measure the cost of one call.

#![allow(
    clippy::expect_used,
    reason = "a benchmark that cannot load its input must stop"
)]

use std::fmt;
use std::hint::black_box;
use std::path::Path;
use std::sync::LazyLock;

use divan::Bencher;
use mathconv::Workspace;
use mathconv_bench::{FormulaFile, Pair, load, pairs, samples};

static FILES: LazyLock<Vec<FormulaFile>> = LazyLock::new(|| {
    load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/formulas")))
        .expect("the benchmark set loads")
});

static PAIRS: LazyLock<Vec<Pair>> =
    LazyLock::new(|| pairs().expect("the engine's formats make converters"));

/// A file and a pair, named as a benchmark argument: `scripts/mathml-latex`.
struct Cell {
    file: &'static FormulaFile,
    pair: &'static Pair,
}

impl fmt::Debug for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self
            .file
            .name
            .strip_suffix(".txt")
            .unwrap_or(&self.file.name)
            .replace('/', "-");
        write!(f, "{name}/{}", self.pair.name)
    }
}

/// A pair, named as a benchmark argument: `mathml-latex`.
struct Format(&'static Pair);

impl fmt::Debug for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.name)
    }
}

fn cells() -> Vec<Cell> {
    FILES
        .iter()
        .flat_map(|file| {
            PAIRS
                .iter()
                .filter(|pair| file.is_for(pair))
                .map(move |pair| Cell { file, pair })
        })
        .collect()
}

fn formats() -> Vec<Format> {
    PAIRS.iter().map(Format).collect()
}

/// Converts every formula of the file once.
fn convert_file_once(cell: &Cell, workspace: &mut Workspace) {
    for formula in &cell.file.formulas {
        black_box(
            cell.pair
                .converter
                .convert(black_box(formula), workspace)
                .output
                .len(),
        );
    }
}

/// A workspace that has converted `input` once, so that its buffers have
/// their working size.
fn warm(pair: &Pair, input: &str) -> Workspace {
    let mut workspace = Workspace::new();
    pair.converter.convert(input, &mut workspace);
    workspace
}

/// A whole file with a reused workspace.
#[divan::bench(args = cells())]
fn convert_file(bencher: Bencher, cell: &Cell) {
    bencher
        .with_inputs(|| {
            let mut workspace = Workspace::new();
            convert_file_once(cell, &mut workspace);
            workspace
        })
        .bench_local_refs(|workspace| convert_file_once(cell, workspace));
}

/// The fixed cost of one call: a formula of one token.
#[divan::bench(args = formats())]
fn one_token(bencher: Bencher, format: &Format) {
    bencher
        .with_inputs(|| warm(format.0, samples(format.0.source).0))
        .bench_local_refs(|workspace| {
            black_box(
                format
                    .0
                    .converter
                    .convert(black_box(samples(format.0.source).0), workspace)
                    .output
                    .len(),
            )
        });
}

/// One call on a formula of the typical size.
#[divan::bench(args = formats())]
fn typical_formula(bencher: Bencher, format: &Format) {
    bencher
        .with_inputs(|| warm(format.0, samples(format.0.source).1))
        .bench_local_refs(|workspace| {
            black_box(
                format
                    .0
                    .converter
                    .convert(black_box(samples(format.0.source).1), workspace)
                    .output
                    .len(),
            )
        });
}

/// The same call with a fresh workspace, which grows its buffers.
#[divan::bench(args = formats())]
fn typical_formula_fresh_workspace(bencher: Bencher, format: &Format) {
    bencher.bench_local(|| {
        let mut workspace = Workspace::new();
        black_box(
            format
                .0
                .converter
                .convert(black_box(samples(format.0.source).1), &mut workspace)
                .output
                .len(),
        )
    });
}

fn main() {
    divan::main();
}
