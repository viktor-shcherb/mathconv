//! `cargo xtask size`: measures the size that each reader and writer adds
//! to the engine, as native code and as the WebAssembly module of the npm
//! package.
//!
//! The engine is built with every format, and once more without each
//! format whose build still has a reader and a writer; what a format adds
//! is the difference. The native code is the example program `convert`,
//! which reaches every format of its build through the names it is given,
//! built in release mode and stripped of symbols. The WebAssembly module is
//! built as `cargo xtask npm` builds it and compressed with gzip.
//!
//! The command writes the measurement to a JSON file (default
//! `target/size.json`) and prints a Markdown table, which it appends to
//! the summary file when one is given. With `--docs` it writes the table
//! of the committed `bench/size.json` into the benchmarks page of the
//! internals documentation; `cargo xtask check` fails when the two differ.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use mathconv::{FORMATS, FormatInfo, Role};
use serde::{Deserialize, Serialize};

use crate::bench::{git, grouped, short};
use crate::{Error, npm, replace_marked, root};

const USAGE: &str = "usage: cargo xtask size [--output <file>] [--summary <file>] | --docs";

/// The committed measurement.
const COMMITTED: &str = "bench/size.json";

/// The page that shows the committed measurement, between the markers.
const PAGE: &str = "docs/internals/04-benchmarks.md";
const START: &str = "<!-- size:start -->\n";
const END: &str = "<!-- size:end -->";

#[derive(Serialize, Deserialize)]
struct Size {
    /// The commit measured.
    commit: String,
    date: String,
    /// The processor architecture and operating system of the native code.
    machine: String,
    /// Whether the WebAssembly module was optimised with `wasm-opt`, as
    /// the published package is.
    wasm_opt: bool,
    builds: Vec<Build>,
}

#[derive(Serialize, Deserialize)]
struct Build {
    features: Vec<String>,
    /// Bytes of the stripped example program.
    native: u64,
    /// Bytes of the WebAssembly module compressed with gzip.
    wasm_gzipped: u64,
}

pub fn run(arguments: &[String]) -> Result<(), Error> {
    if let [flag] = arguments
        && flag == "--docs"
    {
        return write_docs();
    }
    let mut output = root().join("target/size.json");
    let mut summary = None;
    let mut rest = arguments.iter();
    while let Some(flag) = rest.next() {
        let value = rest.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--output" => output = PathBuf::from(value),
            "--summary" => summary = Some(PathBuf::from(value)),
            _ => return Err(USAGE.into()),
        }
    }
    let size = measure()?;
    fs::write(&output, serde_json::to_string_pretty(&size)? + "\n")?;
    let table = table(&size)?;
    print!("{table}");
    if let Some(summary) = summary {
        let mut text = fs::read_to_string(&summary).unwrap_or_default();
        text.push_str("## Size\n\n");
        text.push_str(&table);
        fs::write(summary, text)?;
    }
    Ok(())
}

/// Builds the engine with every format and without each one in turn.
fn measure() -> Result<Size, Error> {
    let all: Vec<&str> = FORMATS.iter().map(|format| format.feature).collect();
    let mut sets = vec![all.clone()];
    for format in FORMATS {
        let without: Vec<&str> = all
            .iter()
            .copied()
            .filter(|feature| *feature != format.feature)
            .collect();
        if has_both(&without) {
            sets.push(without);
        }
    }
    let directory = root().join("target/size");
    let mut builds = Vec::new();
    for features in sets {
        eprintln!("size: building with {}", features.join(", "));
        builds.push(Build {
            native: native(&directory, &features)?,
            wasm_gzipped: webassembly(&directory, &features)?,
            features: features
                .iter()
                .map(|feature| (*feature).to_owned())
                .collect(),
        });
    }
    Ok(Size {
        commit: git(&root(), &["rev-parse", "HEAD"])?,
        date: crate::release::today(),
        machine: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        wasm_opt: Command::new("wasm-opt").arg("--version").output().is_ok(),
        builds,
    })
}

/// Whether the features build a reader and a writer.
fn has_both(features: &[&str]) -> bool {
    let has = |role| {
        FORMATS
            .iter()
            .any(|format| format.role == role && features.contains(&format.feature))
    };
    has(Role::Source) && has(Role::Target)
}

/// The size of the stripped example program built with `features`.
fn native(directory: &Path, features: &[&str]) -> Result<u64, Error> {
    let target_dir = directory.join("native");
    let status = Command::new("cargo")
        .args([
            "build",
            "--quiet",
            "--release",
            "--package",
            "mathconv",
            "--example",
            "convert",
            "--no-default-features",
            "--features",
        ])
        .arg(features.join(","))
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("CARGO_PROFILE_RELEASE_STRIP", "symbols")
        .current_dir(root())
        .status()?;
    if !status.success() {
        return Err(format!("building the example with {} failed", features.join(", ")).into());
    }
    let program = target_dir
        .join("release/examples/convert")
        .with_extension(std::env::consts::EXE_EXTENSION);
    Ok(fs::metadata(program)?.len())
}

/// The gzipped size of the WebAssembly module built with `features`.
fn webassembly(directory: &Path, features: &[&str]) -> Result<u64, Error> {
    let out = directory.join("module");
    if out.exists() {
        fs::remove_dir_all(&out)?;
    }
    fs::create_dir_all(&out)?;
    let tree = binding_tree(directory)?;
    let module = npm::webassembly(&tree, &directory.join("wasm"), &out, Some(features))?;
    Ok(u64::try_from(npm::gzipped(&fs::read(module)?)?)?)
}

/// A workspace in `directory` of the engine and a copy of the binding
/// crate that leaves out the engine's default features, so that a build
/// can choose them. The binding of the repository keeps every format,
/// and builds against released engines, which the website runs.
fn binding_tree(directory: &Path) -> Result<PathBuf, Error> {
    let tree = directory.join("tree");
    if tree.exists() {
        fs::remove_dir_all(&tree)?;
    }
    let binding = tree.join("crates/mathconv-wasm");
    crate::site::copy_tree(
        &root().join("crates/mathconv-wasm/src"),
        &binding.join("src"),
    )?;
    let manifest = fs::read_to_string(root().join("crates/mathconv-wasm/Cargo.toml"))?;
    let dependency = "mathconv = { path = \"../mathconv\" }";
    if !manifest.contains(dependency) {
        return Err(format!("the binding's manifest has no line `{dependency}`").into());
    }
    fs::write(
        binding.join("Cargo.toml"),
        manifest.replace(
            dependency,
            &format!(
                "mathconv = {{ path = \"{}\", default-features = false }}",
                root().join("crates/mathconv").display()
            ),
        ),
    )?;
    let workspace = fs::read_to_string(root().join("Cargo.toml"))?;
    let members = workspace
        .lines()
        .find(|line| line.starts_with("members = "))
        .ok_or("the workspace manifest has no members line")?;
    fs::write(
        tree.join("Cargo.toml"),
        workspace.replace(members, "members = [\"crates/mathconv-wasm\"]"),
    )?;
    fs::copy(root().join("Cargo.lock"), tree.join("Cargo.lock"))?;
    Ok(tree)
}

/// The Markdown table of a measurement: what each format adds, and the
/// size of the build with every format.
fn table(size: &Size) -> Result<String, Error> {
    let all = size.builds.first().ok_or("the measurement has no builds")?;
    let mut table = format!(
        "Measured at {} on {}; native code for {}{}.\n\n\
         | Feature | Native code, stripped | WebAssembly module, gzipped |\n\
         | --- | ---: | ---: |\n",
        short(&size.commit),
        size.date,
        size.machine,
        if size.wasm_opt {
            ""
        } else {
            ", WebAssembly not optimised with wasm-opt"
        },
    );
    for format in FORMATS {
        let without = size
            .builds
            .iter()
            .find(|build| !build.features.iter().any(|f| f == format.feature));
        let (native, wasm) = without.map_or_else(
            || {
                let only = format!("in every build, as the only {}", kind(format));
                (only.clone(), only)
            },
            |build| {
                (
                    format!("{} bytes", grouped(difference(all.native, build.native))),
                    format!(
                        "{} bytes",
                        grouped(difference(all.wasm_gzipped, build.wasm_gzipped))
                    ),
                )
            },
        );
        writeln!(table, "| `{}` | {native} | {wasm} |", format.feature)?;
    }
    writeln!(
        table,
        "| every format | {} bytes | {} bytes |",
        grouped(bytes(all.native)),
        grouped(bytes(all.wasm_gzipped))
    )?;
    Ok(table)
}

/// The bytes that a build without a format lacks, as a figure.
fn difference(all: u64, without: u64) -> f64 {
    bytes(all.saturating_sub(without))
}

#[allow(
    clippy::cast_precision_loss,
    reason = "sizes stay far below 2^52 bytes"
)]
fn bytes(count: u64) -> f64 {
    count as f64
}

fn kind(format: &FormatInfo) -> &'static str {
    match format.role {
        Role::Source => "reader",
        Role::Target => "writer",
    }
}

/// The page with the table of the committed measurement.
fn page_with_table() -> Result<(PathBuf, String, String), Error> {
    let committed: Size = serde_json::from_str(&fs::read_to_string(root().join(COMMITTED))?)
        .map_err(|error| format!("{COMMITTED}: {error}"))?;
    let path = root().join(PAGE);
    let text = fs::read_to_string(&path)?;
    let updated = replace_marked(&text, START, END, &table(&committed)?)?;
    Ok((path, text, updated))
}

/// Writes the table of the committed measurement into the page.
fn write_docs() -> Result<(), Error> {
    let (path, _, updated) = page_with_table()?;
    fs::write(path, updated)?;
    Ok(())
}

/// The check of `cargo xtask check`: the page shows the committed
/// measurement.
pub fn check_docs() -> Result<(), Error> {
    let (_, text, updated) = page_with_table()?;
    if text == updated {
        Ok(())
    } else {
        Err(format!("{PAGE} does not show {COMMITTED}; run `cargo xtask size --docs`").into())
    }
}
