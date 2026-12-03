//! `cargo xtask bench` and `cargo xtask gate`: the benchmark report and
//! the benchmark gate.
//!
//! Both run the driver in `bench/`, a program that converts the formulas
//! of `bench/formulas/` and is built in release mode. The report shows
//! the speed of the current tree. The gate builds the driver for the
//! current tree and for the base commit, runs both on the current
//! tree's formulas, and compares them.
//!
//! Where Cachegrind runs (Linux with Valgrind), the measure is executed
//! instructions, which do not vary from run to run. Elsewhere the gate
//! compares wall-clock times and only warns.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::{Error, root};

/// The gate fails when the instructions of all files together grow by
/// more than this many percent.
const TOTAL_LIMIT: f64 = 1.0;
/// The gate fails when the instructions for one file and pair grow by
/// more than this many percent.
const FILE_LIMIT: f64 = 3.0;
/// The same limits for wall-clock times, which only warn. Times on a
/// shared machine vary by several percent.
const TOTAL_TIME_LIMIT: f64 = 5.0;
const FILE_TIME_LIMIT: f64 = 25.0;

/// One benchmark file converted with one pair of formats.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Cell {
    file: String,
    pair: String,
}

/// The measurements of the driver for one cell.
#[derive(Clone, Copy, Debug)]
struct Measure {
    formulas: u32,
    value: f64,
}

type Measures = BTreeMap<Cell, Measure>;

/// `cargo xtask bench`: prints the speed of the current tree, and its
/// instruction counts where Cachegrind is available.
pub fn report() -> Result<(), Error> {
    let work = work_dir()?;
    let binary = build(&root(), &work.join("current"))?;
    let formulas = root().join("bench/formulas");
    let times = wall_clock(&binary, &formulas)?;
    print!("{}", throughput_table(&times));
    if cachegrind_available() {
        let counts = instructions(&binary, &formulas, &work)?;
        print!("\n{}", instruction_table(&counts));
    } else {
        println!("\nCachegrind is not available here; instruction counts are not reported.");
    }
    Ok(())
}

/// `cargo xtask gate`: compares the current tree with the base commit.
pub fn gate(base: Option<&str>) -> Result<(), Error> {
    let root = root();
    let work = work_dir()?;
    let base = base_revision(&root, base)?;
    println!("gate: base {base}");
    let current = build(&root, &work.join("current"))?;
    let base_source = extract(&root, &base, &work.join("base-source"))?;
    let base_binary = build(&base_source, &work.join("base"))?;
    let formulas = root.join("bench/formulas");
    if cfg!(target_os = "linux") {
        if !cachegrind_available() {
            return Err("the gate needs Valgrind, which was not found; install it".into());
        }
        let before = instructions(&base_binary, &formulas, &work)?;
        let after = instructions(&current, &formulas, &work)?;
        compare(
            &before,
            &after,
            "instructions",
            TOTAL_LIMIT,
            FILE_LIMIT,
            true,
        )
    } else {
        println!(
            "gate: Cachegrind runs on Linux only. This is a wall-clock comparison, which only\n\
             warns; the authoritative gate runs in continuous integration."
        );
        // Interleave the runs so that drift of the machine affects both.
        let mut before = wall_clock(&base_binary, &formulas)?;
        let mut after = wall_clock(&current, &formulas)?;
        for (older, newer) in [(&mut before, &base_binary), (&mut after, &current)] {
            for (cell, measure) in wall_clock(newer, &formulas)? {
                if let Some(kept) = older.get_mut(&cell) {
                    kept.value = kept.value.min(measure.value);
                }
            }
        }
        compare(
            &before,
            &after,
            "time",
            TOTAL_TIME_LIMIT,
            FILE_TIME_LIMIT,
            false,
        )
    }
}

/// The directory for build output and extracted sources.
fn work_dir() -> Result<PathBuf, Error> {
    let work = root().join("target-bench");
    fs::create_dir_all(&work)?;
    Ok(work)
}

/// Runs a command and returns its standard output; fails unless it succeeds.
fn output(command: &mut Command) -> Result<String, Error> {
    let result = command.output()?;
    if !result.status.success() {
        return Err(format!(
            "{} failed: {}",
            command.get_program().to_string_lossy(),
            String::from_utf8_lossy(&result.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}

fn git(root: &Path, arguments: &[&str]) -> Result<String, Error> {
    Ok(
        output(Command::new("git").args(arguments).current_dir(root))?
            .trim()
            .to_owned(),
    )
}

/// The commit the gate compares against: the one given, else the merge
/// base with `origin/main`. A tree that is already part of `main` and
/// has no uncommitted changes is compared with the commit before it.
fn base_revision(root: &Path, given: Option<&str>) -> Result<String, Error> {
    if let Some(revision) = given {
        return git(
            root,
            &["rev-parse", "--verify", &format!("{revision}^{{commit}}")],
        );
    }
    let on_main = Command::new("git")
        .args(["merge-base", "--is-ancestor", "HEAD", "origin/main"])
        .current_dir(root)
        .status()?
        .success();
    let clean = git(root, &["status", "--porcelain"])?.is_empty();
    let base = if on_main && clean {
        git(root, &["rev-parse", "--verify", "HEAD^1"])
    } else {
        git(root, &["merge-base", "HEAD", "origin/main"])
    };
    base.map_err(|error| {
        format!("cannot find the base commit ({error}); give one with --base").into()
    })
}

/// Writes the files of a commit into an empty directory, and makes sure
/// it contains the benchmark driver.
fn extract(root: &Path, revision: &str, directory: &Path) -> Result<PathBuf, Error> {
    if directory.exists() {
        fs::remove_dir_all(directory)?;
    }
    fs::create_dir_all(directory)?;
    let mut archive = Command::new("git")
        .args(["archive", "--format=tar", revision])
        .current_dir(root)
        .stdout(Stdio::piped())
        .spawn()?;
    let status = Command::new("tar")
        .args(["-x", "-C"])
        .arg(directory)
        .stdin(archive.stdout.take().ok_or("no archive output")?)
        .status()?;
    if !archive.wait()?.success() || !status.success() {
        return Err(format!("cannot extract {revision}").into());
    }
    // A commit from before the driver existed is measured with the
    // current driver, which uses only the engine's public interface.
    if !directory.join("bench/Cargo.toml").exists() {
        copy_directory(&root.join("bench/src"), &directory.join("bench/src"))?;
        fs::copy(
            root.join("bench/Cargo.toml"),
            directory.join("bench/Cargo.toml"),
        )?;
        let manifest = directory.join("Cargo.toml");
        let text = fs::read_to_string(&manifest)?;
        let text = text.replacen("members = [", "members = [\"bench\", ", 1);
        fs::write(manifest, text)?;
    }
    Ok(directory.to_owned())
}

fn copy_directory(from: &Path, to: &Path) -> Result<(), Error> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_directory(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Builds the driver of the tree at `source` in release mode.
fn build(source: &Path, target_dir: &Path) -> Result<PathBuf, Error> {
    let status = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--quiet",
            "--package",
            "mathconv-bench",
        ])
        .arg("--target-dir")
        .arg(target_dir)
        .current_dir(source)
        .status()?;
    if !status.success() {
        return Err(format!(
            "the benchmark driver of {} does not build",
            source.display()
        )
        .into());
    }
    let name = format!("mathconv-bench{}", std::env::consts::EXE_SUFFIX);
    Ok(target_dir.join("release").join(name))
}

/// The best time in seconds of one pass over each file with each pair.
fn wall_clock(binary: &Path, formulas: &Path) -> Result<Measures, Error> {
    let text = output(Command::new(binary).arg("time").arg(formulas))?;
    let mut measures = Measures::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [file, pair, count, seconds] = fields.as_slice() else {
            return Err(format!("unexpected driver output: {line}").into());
        };
        let cell = Cell {
            file: (*file).to_owned(),
            pair: (*pair).to_owned(),
        };
        measures.insert(
            cell,
            Measure {
                formulas: count.parse()?,
                value: seconds.parse()?,
            },
        );
    }
    Ok(measures)
}

fn cachegrind_available() -> bool {
    Command::new("valgrind")
        .arg("--version")
        .output()
        .is_ok_and(|result| result.status.success())
}

/// The instructions of one pass over each file with each pair, from
/// Cachegrind runs of the driver. A run converts the file once and a
/// second run twice; the difference is one pass over a workspace that
/// has already grown, without the start of the program and the reading
/// of the file.
fn instructions(binary: &Path, formulas: &Path, work: &Path) -> Result<Measures, Error> {
    let listing = output(Command::new(binary).arg("list").arg(formulas))?;
    let mut cells = Vec::new();
    for line in listing.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [file, pair, count] = fields.as_slice() else {
            return Err(format!("unexpected driver output: {line}").into());
        };
        cells.push((
            Cell {
                file: (*file).to_owned(),
                pair: (*pair).to_owned(),
            },
            count.parse::<u32>()?,
        ));
    }
    // Cachegrind runs are independent and single-threaded.
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Measures::new());
    let failure = Mutex::new(None);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some((cell, count)) = cells.get(index) else {
                        return;
                    };
                    let run = |passes: u32| cachegrind(binary, formulas, work, index, cell, passes);
                    match (run(1), run(2)) {
                        (Ok(one), Ok(two)) => {
                            let value = two.saturating_sub(one);
                            if let Ok(mut done) = done.lock() {
                                done.insert(
                                    cell.clone(),
                                    Measure {
                                        formulas: *count,
                                        #[allow(clippy::cast_precision_loss)]
                                        value: value as f64,
                                    },
                                );
                            }
                        }
                        (Err(error), _) | (_, Err(error)) => {
                            if let Ok(mut failure) = failure.lock() {
                                failure.get_or_insert(error);
                            }
                        }
                    }
                }
            });
        }
    });
    if let Some(error) = failure.into_inner().ok().flatten() {
        return Err(error.into());
    }
    done.into_inner()
        .map_err(|_| "a measuring thread panicked".into())
}

/// The instructions a Cachegrind run of the driver executed in total.
fn cachegrind(
    binary: &Path,
    formulas: &Path,
    work: &Path,
    index: usize,
    cell: &Cell,
    passes: u32,
) -> Result<u64, String> {
    let out = work.join(format!("cachegrind-{index}-{passes}.out"));
    let result = Command::new("valgrind")
        .args(["--tool=cachegrind", "--cache-sim=no"])
        .arg(format!("--cachegrind-out-file={}", out.display()))
        .arg(binary)
        .arg("count")
        .arg(formulas)
        .arg(&cell.file)
        .arg(&cell.pair)
        .arg(passes.to_string())
        .output()
        .map_err(|error| error.to_string())?;
    let summary = fs::read_to_string(&out);
    let _ = fs::remove_file(&out);
    if !result.status.success() {
        return Err(format!(
            "Cachegrind failed on {} {}: {}",
            cell.file,
            cell.pair,
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    summary.map_err(|error| error.to_string()).and_then(|text| {
        instruction_summary(&text).ok_or_else(|| format!("no instruction count in:\n{text}"))
    })
}

/// The total instructions of a Cachegrind output file, whose last
/// lines read `events: Ir` and `summary: 1234567` when only
/// instructions are counted.
fn instruction_summary(file: &str) -> Option<u64> {
    let events = file.lines().find_map(|line| line.strip_prefix("events:"))?;
    let column = events.split_whitespace().position(|event| event == "Ir")?;
    let summary = file
        .lines()
        .find_map(|line| line.strip_prefix("summary:"))?;
    summary.split_whitespace().nth(column)?.parse().ok()
}

/// Digits grouped in threes.
fn grouped(number: f64) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let digits = (number.round() as u64).to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

fn pairs_of(measures: &Measures) -> Vec<&str> {
    let mut pairs: Vec<&str> = measures.keys().map(|cell| cell.pair.as_str()).collect();
    pairs.sort_unstable();
    pairs.dedup();
    pairs
}

fn files_of(measures: &Measures) -> Vec<&str> {
    let mut files: Vec<&str> = measures.keys().map(|cell| cell.file.as_str()).collect();
    files.dedup();
    files
}

fn find<'a>(measures: &'a Measures, file: &str, pair: &str) -> Option<&'a Measure> {
    measures.get(&Cell {
        file: file.to_owned(),
        pair: pair.to_owned(),
    })
}

/// Formulas per second, per file and in total.
fn throughput_table(times: &Measures) -> String {
    let pairs = pairs_of(times);
    let mut table = String::from("formulas per second on one core, best of several runs\n\n");
    let _ = write!(table, "{:<18}{:>9}", "file", "formulas");
    for pair in &pairs {
        let _ = write!(table, "{pair:>16}");
    }
    table.push('\n');
    for file in files_of(times) {
        let formulas = pairs.first().and_then(|pair| find(times, file, pair));
        let _ = write!(table, "{file:<18}{:>9}", formulas.map_or(0, |m| m.formulas));
        for pair in &pairs {
            let rate = find(times, file, pair).map_or(0.0, |m| f64::from(m.formulas) / m.value);
            let _ = write!(table, "{:>16}", grouped(rate));
        }
        table.push('\n');
    }
    let _ = write!(
        table,
        "{:<18}{:>9}",
        "all files",
        total_formulas(times, &pairs)
    );
    for pair in &pairs {
        let (formulas, seconds) = times
            .iter()
            .filter(|(cell, _)| cell.pair == *pair)
            .fold((0.0, 0.0), |(f, s), (_, m)| {
                (f + f64::from(m.formulas), s + m.value)
            });
        let _ = write!(table, "{:>16}", grouped(formulas / seconds));
    }
    table.push('\n');
    table
}

fn total_formulas(measures: &Measures, pairs: &[&str]) -> u32 {
    pairs.first().map_or(0, |pair| {
        measures
            .iter()
            .filter(|(cell, _)| cell.pair == *pair)
            .map(|(_, m)| m.formulas)
            .sum()
    })
}

/// Instructions of one pass, per file and in total.
fn instruction_table(counts: &Measures) -> String {
    let pairs = pairs_of(counts);
    let mut table = String::from("instructions executed by one pass (Cachegrind)\n\n");
    let _ = write!(table, "{:<18}", "file");
    for pair in &pairs {
        let _ = write!(table, "{pair:>16}");
    }
    table.push('\n');
    for file in files_of(counts) {
        let _ = write!(table, "{file:<18}");
        for pair in &pairs {
            let _ = write!(
                table,
                "{:>16}",
                grouped(find(counts, file, pair).map_or(0.0, |m| m.value))
            );
        }
        table.push('\n');
    }
    let _ = write!(table, "{:<18}", "all files");
    for pair in &pairs {
        let total: f64 = counts
            .iter()
            .filter(|(cell, _)| cell.pair == *pair)
            .map(|(_, m)| m.value)
            .sum();
        let _ = write!(table, "{:>16}", grouped(total));
    }
    table.push('\n');
    table
}

/// The change from `before` to `after` in percent.
fn change(before: f64, after: f64) -> f64 {
    if before > 0.0 {
        (after - before) / before * 100.0
    } else {
        0.0
    }
}

/// Prints the comparison and, when `enforce` is set, fails if a limit is
/// exceeded; otherwise it only warns.
fn compare(
    before: &Measures,
    after: &Measures,
    unit: &str,
    total_limit: f64,
    file_limit: f64,
    enforce: bool,
) -> Result<(), Error> {
    println!("\n{unit} of one pass, base commit against current tree\n");
    println!(
        "{:<18}{:<15}{:>16}{:>16}{:>9}",
        "file", "pair", "base", "current", "change"
    );
    let mut exceeded = Vec::new();
    let mut totals: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for (cell, now) in after {
        let Some(then) = before.get(cell) else {
            return Err(format!(
                "the base commit has no measure for {} {}",
                cell.file, cell.pair
            )
            .into());
        };
        let percent = change(then.value, now.value);
        let flag = if percent > file_limit {
            exceeded.push(format!(
                "{} {}: {percent:+.1}% {unit}, limit {file_limit}%",
                cell.file, cell.pair
            ));
            "  over the limit"
        } else {
            ""
        };
        let shown = |value: f64| {
            if unit == "instructions" {
                grouped(value)
            } else {
                format!("{:.1} us", value * 1e6)
            }
        };
        println!(
            "{:<18}{:<15}{:>16}{:>16}{percent:>+8.1}%{flag}",
            cell.file,
            cell.pair,
            shown(then.value),
            shown(now.value)
        );
        let sum = totals.entry(cell.pair.as_str()).or_default();
        sum.0 += then.value;
        sum.1 += now.value;
    }
    let (all_before, all_after) = totals
        .values()
        .fold((0.0, 0.0), |(b, a), (x, y)| (b + x, a + y));
    let percent = change(all_before, all_after);
    println!("\ntotal change over all files and pairs: {percent:+.2}% (limit {total_limit}%)");
    if percent > total_limit {
        exceeded.push(format!(
            "all files together: {percent:+.2}% {unit}, limit {total_limit}%"
        ));
    }
    if exceeded.is_empty() {
        println!("gate: passed");
        return Ok(());
    }
    if enforce {
        Err(format!("gate: failed\n  {}", exceeded.join("\n  ")).into())
    } else {
        println!("gate: warning, not a failure (wall-clock times are noisy)");
        for line in exceeded {
            println!("  {line}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_instruction_total() {
        let file =
            "desc: I1 cache: \ncmd: x count\nevents: Ir\nfl=a\nfn=main\n1 5\nsummary: 1234567\n";
        assert_eq!(instruction_summary(file), Some(1_234_567));
        let more = "events: Ir I1mr\nsummary: 42 7\n";
        assert_eq!(instruction_summary(more), Some(42));
        assert_eq!(instruction_summary("events: Dr\nsummary: 1\n"), None);
    }

    #[test]
    fn groups_digits() {
        assert_eq!(grouped(0.0), "0");
        assert_eq!(grouped(1234.0), "1,234");
        assert_eq!(grouped(12_345_678.0), "12,345,678");
    }
}
