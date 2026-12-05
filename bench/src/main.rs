//! The benchmark driver, run by `cargo xtask bench` and `cargo xtask gate`.
//!
//! ```text
//! mathconv-bench list  <dir>                       file, pair and formula count per line
//! mathconv-bench time  <dir>                       best time of one pass per file and pair
//! mathconv-bench count <dir> <file> <pair> <passes> converts the file `passes` times
//! mathconv-bench digest <dir> <file> <pair>        one digest of the result per formula
//! ```
//!
//! A digest covers the output, the display flag, where the output came
//! from and the fallbacks, so two trees that print the same digests do
//! the same conversion.
//!
//! All output goes to standard output as tab-separated lines. `count` is
//! the program Cachegrind runs: the instructions of one pass are the
//! difference between a run of two passes and a run of one.

use std::hint::black_box;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use mathconv::Workspace;
use mathconv_bench::{FormulaFile, Pair, load, pairs};

/// Timed runs per file and pair; the best one is reported.
const RUNS: u32 = 9;
/// A timed run lasts at least this long, so that the clock resolution
/// does not matter.
const RUN_TIME: Duration = Duration::from_millis(10);

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["list", directory] => cells(directory, |file, pair| {
            println!("{}\t{}\t{}", file.name, pair.name, file.formulas.len());
        }),
        ["time", directory] => cells(directory, |file, pair| {
            let (formulas, seconds) = time(file, pair);
            println!("{}\t{}\t{formulas}\t{seconds:e}", file.name, pair.name);
        }),
        ["count", directory, file, pair, passes] => count(directory, file, pair, passes),
        ["digest", directory, file, pair] => digest(directory, file, pair),
        _ => Err(
            "usage: mathconv-bench list|time <dir>, count <dir> <file> <pair> <passes>, or digest <dir> <file> <pair>"
                .to_owned(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Calls `each` for every file and pair, files in name order.
fn cells(directory: &str, mut each: impl FnMut(&FormulaFile, &Pair)) -> Result<(), String> {
    let pairs = pairs()?;
    for file in load(Path::new(directory))? {
        for pair in pairs.iter().filter(|pair| file.is_for(pair)) {
            each(&file, pair);
        }
    }
    Ok(())
}

/// Converts every formula of the file once with the workspace given.
#[inline(never)]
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

/// The number of formulas and the best time in seconds of one pass.
fn time(file: &FormulaFile, pair: &Pair) -> (usize, f64) {
    let mut workspace = Workspace::new();
    // The first pass grows the workspace buffers, and its time tells how
    // many passes make a run.
    let start = Instant::now();
    convert_pass(file, pair, &mut workspace);
    let first = start.elapsed();
    let passes = u32::try_from(RUN_TIME.as_nanos() / first.as_nanos().max(1) + 1).unwrap_or(1);
    let mut best = f64::INFINITY;
    for _ in 0..RUNS {
        let start = Instant::now();
        for _ in 0..passes {
            convert_pass(file, pair, &mut workspace);
        }
        best = best.min(start.elapsed().as_secs_f64() / f64::from(passes));
    }
    (file.formulas.len(), best)
}

/// The named file and pair of a directory.
fn select(directory: &str, file: &str, pair: &str) -> Result<(FormulaFile, Pair), String> {
    let file = load(Path::new(directory))?
        .into_iter()
        .find(|candidate| candidate.name == file)
        .ok_or_else(|| format!("no benchmark file {file}"))?;
    let pair = pairs()?
        .into_iter()
        .find(|candidate| candidate.name == pair && file.is_for(candidate))
        .ok_or_else(|| format!("no pair {pair} for {}", file.name))?;
    Ok((file, pair))
}

fn count(directory: &str, file: &str, pair: &str, passes: &str) -> Result<(), String> {
    let passes: u32 = passes
        .parse()
        .map_err(|_| format!("bad pass count {passes}"))?;
    let (file, pair) = select(directory, file, pair)?;
    let mut workspace = Workspace::new();
    for _ in 0..passes {
        convert_pass(&file, &pair, &mut workspace);
    }
    println!("{}\t{}\t{}", file.name, pair.name, file.formulas.len());
    Ok(())
}

/// Prints one digest per formula of the file.
fn digest(directory: &str, file: &str, pair: &str) -> Result<(), String> {
    let (file, pair) = select(directory, file, pair)?;
    let mut workspace = Workspace::new();
    for formula in &file.formulas {
        let result = pair.converter.convert(formula, &mut workspace);
        let mut hash = Fnv::new();
        hash.add(result.output.as_bytes());
        hash.add(&[u8::from(result.display)]);
        hash.add(result.taken_from.name().as_bytes());
        for fallback in result.fallbacks.iter() {
            hash.add(fallback.code.name().as_bytes());
            hash.add(fallback.detail.as_bytes());
        }
        println!("{:016x}", hash.finish());
    }
    Ok(())
}

/// The FNV-1a hash. Each added part is followed by a separator byte, so
/// that moving a byte between parts changes the hash.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn add(&mut self, bytes: &[u8]) {
        for byte in bytes.iter().chain(&[0xff]) {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
