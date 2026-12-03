//! `cargo xtask fuzz`: runs the fuzz targets for a bounded time.
//!
//! `cargo fuzz` builds the targets in `fuzz/` with a nightly toolchain.
//! Before a run, the seed corpus of `parse_and_convert` is written to
//! `fuzz/corpus/`: the inputs of the test cases and the benchmark
//! formulas, one file per distinct input, named by its hash.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use mathconv_cases::{Case, case_paths};
use sha2::{Digest, Sha256};

use crate::download::hex;
use crate::{Error, root};

/// The targets, in the order they run.
const TARGETS: [&str; 2] = ["parse_and_convert", "structured"];

/// The target that starts from the seed corpus and the dictionary.
const BYTE_TARGET: &str = "parse_and_convert";

/// How long one target runs by default, in seconds.
const DEFAULT_SECONDS: u64 = 60;

/// The options of every `cargo fuzz` call. Debug assertions and
/// overflow checks stay on. The address sanitizer stays on too: it is
/// the one that reports a stack overflow with its reproducer, which the
/// engine's guarantee that every input gets a result includes.
const BUILD_OPTIONS: [&str; 1] = ["--debug-assertions"];

/// The options of libFuzzer for each target. The byte target takes
/// inputs long enough for a run of 50,000 combining marks, 100,000
/// bytes, and starts from the seeds and the dictionary. The input of the
/// structured target describes a formula, so a thousand bytes, all of
/// them from the start, reach more of the grammar than the fuzzer's
/// gradual growth of inputs does in a short run.
fn options(target: &str) -> &'static [&'static str] {
    if target == BYTE_TARGET {
        &["-max_len=131072", "-dict=fuzz/mathml.dict"]
    } else {
        &["-max_len=1024", "-len_control=0"]
    }
}

/// Runs the targets named in `arguments`, or all of them.
pub fn run(arguments: &[String]) -> Result<(), Error> {
    let mut seconds = DEFAULT_SECONDS;
    let mut targets = Vec::new();
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        if argument == "--seconds" {
            seconds = arguments
                .next()
                .and_then(|value| value.parse().ok())
                .ok_or("--seconds takes a number of seconds")?;
        } else if let Some(target) = TARGETS.iter().find(|target| *target == argument) {
            targets.push(*target);
        } else {
            return Err(format!(
                "unknown fuzz argument `{argument}`; the targets are {}",
                TARGETS.join(" and ")
            )
            .into());
        }
    }
    if targets.is_empty() {
        targets.extend(TARGETS);
    }
    if !cargo_fuzz_available() {
        return Err("fuzzing needs a nightly toolchain and cargo-fuzz:\n  \
                    rustup toolchain install nightly --profile minimal\n  \
                    cargo install cargo-fuzz --locked"
            .into());
    }
    let written = write_seeds(&root().join("fuzz/corpus").join(BYTE_TARGET))?;
    eprintln!("fuzz: {written} new seeds");
    let mut failed = Vec::new();
    for target in targets {
        eprintln!("fuzz: {target} for {seconds} seconds");
        if let Err(error) = fuzz(target, seconds) {
            eprintln!("fuzz: {target} failed: {error}");
            failed.push(target);
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("fuzz findings in: {}", failed.join(", ")).into())
    }
}

fn cargo_fuzz_available() -> bool {
    Command::new("cargo")
        .args(["+nightly", "fuzz", "--version"])
        .output()
        .is_ok_and(|output| output.status.success())
}

/// Runs one target and, when it fails, names the inputs it left in
/// `fuzz/artifacts/<target>/` and how to replay them.
fn fuzz(target: &str, seconds: u64) -> Result<(), Error> {
    let artifacts = root().join("fuzz/artifacts").join(target);
    let before = files(&artifacts);
    let mut command = Command::new("cargo");
    command
        .args(["+nightly", "fuzz", "run"])
        .args(BUILD_OPTIONS)
        .arg(target)
        .arg("--")
        .arg(format!("-max_total_time={seconds}"))
        .arg("-timeout=30")
        .current_dir(root());
    command.args(options(target));
    if command.status()?.success() {
        return Ok(());
    }
    let found: Vec<PathBuf> = files(&artifacts)
        .into_iter()
        .filter(|path| !before.contains(path))
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| !name.to_string_lossy().starts_with("slow-unit"))
        })
        .collect();
    for path in &found {
        let path = path.strip_prefix(root()).unwrap_or(path).display();
        eprintln!("fuzz: reproducer {path}");
        eprintln!(
            "fuzz: replay with: cargo +nightly fuzz run {} {target} {path}",
            BUILD_OPTIONS.join(" ")
        );
        eprintln!(
            "fuzz: minimise with: cargo +nightly fuzz tmin {} {target} {path}",
            BUILD_OPTIONS.join(" ")
        );
    }
    Err(if found.is_empty() {
        "the fuzzer failed without writing a reproducer".into()
    } else {
        format!("{} reproducer(s) written", found.len()).into()
    })
}

fn files(directory: &Path) -> BTreeSet<PathBuf> {
    fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect()
}

/// Writes the seeds that `directory` does not hold yet and returns their
/// number.
fn write_seeds(directory: &Path) -> Result<usize, Error> {
    fs::create_dir_all(directory)?;
    let mut written = 0;
    let mut seed = |input: &str| -> Result<(), Error> {
        let digest = Sha256::digest(input.as_bytes());
        let name = hex(digest.get(..10).unwrap_or_default());
        let path = directory.join(name);
        if !path.exists() {
            fs::write(path, input)?;
            written += 1;
        }
        Ok(())
    };
    for path in case_paths(&root().join("tests/cases"))? {
        if path.file_name().is_some_and(|name| name == "tags.toml") {
            continue;
        }
        seed(&Case::read(&path)?.input)?;
    }
    for entry in fs::read_dir(root().join("bench/formulas"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "txt") {
            for line in fs::read_to_string(path)?.lines() {
                seed(line)?;
            }
        }
    }
    Ok(written)
}
