//! `cargo xtask bench` and `cargo xtask gate`: the benchmark report and
//! the benchmark gate.
//!
//! Both run the driver in `bench/`, a program that converts the formulas
//! of `bench/formulas/` and is built in release mode. The report shows
//! the speed of the current tree. The gate builds the driver for the
//! current tree, for the base commit and for the last release, runs them
//! on the current tree's formulas, and compares the current tree with
//! each of the other two.
//!
//! Where Cachegrind runs (Linux with Valgrind), the measure is executed
//! instructions, which do not vary from run to run. Elsewhere the gate
//! compares wall-clock times and only warns.
//!
//! A change that makes the engine do more work, such as converting an
//! element it used to skip, raises the instruction count without being a
//! regression. The gate therefore compares the digests of the converted
//! outputs of the two trees, formula by formula. Only the formulas whose
//! output is the same in both trees are held to the limits; the others
//! are reported.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::{Error, root};

/// The gate fails when the instructions of all formulas with unchanged
/// output grow by more than this many percent.
const TOTAL_LIMIT: f64 = 1.0;
/// The gate fails when the instructions of the formulas of one file and
/// pair with unchanged output grow by more than this many percent.
const FILE_LIMIT: f64 = 3.0;
/// The gate fails when the instructions of all formulas whose output is
/// the same as in the last release grow by more than this many percent
/// since that release.
const RELEASE_TOTAL_LIMIT: f64 = 3.0;
/// The same since the last release, for one file and pair.
const RELEASE_FILE_LIMIT: f64 = 5.0;
/// The same limits for wall-clock times, which only warn. Times on a
/// shared machine vary by several percent.
const TOTAL_TIME_LIMIT: f64 = 5.0;
const FILE_TIME_LIMIT: f64 = 25.0;

/// The text the driver's source contains when it has every command the
/// gate uses.
const DRIVER_COMMANDS_MARKER: &str = "\"digest\"";

/// One benchmark file converted with one pair of formats.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cell {
    pub file: String,
    pub pair: String,
}

/// The measurements of the driver for one cell.
#[derive(Clone, Copy, Debug)]
pub struct Measure {
    pub formulas: u32,
    pub value: f64,
}

pub type Measures = BTreeMap<Cell, Measure>;

/// `cargo xtask bench`: prints the speed of the current tree, and its
/// instruction counts where Cachegrind is available.
pub fn report() -> Result<(), Error> {
    let work = work_dir()?;
    let binary = build(&root(), &work.join("current"))?;
    let formulas = root().join("bench/formulas");
    let times = wall_clock(&binary, &formulas)?;
    print!("{}", throughput_table(&times));
    if cachegrind_available() {
        let counts = instructions(&binary, &formulas, &work, None)?;
        print!("\n{}", instruction_table(&counts));
    } else {
        println!("\nCachegrind is not available here; instruction counts are not reported.");
    }
    println!(
        "\nThe CodSpeed benchmarks (whole files, single calls and cold starts) run with \
         `cargo bench --package mathconv-bench`."
    );
    Ok(())
}

/// Builds the driver of the current tree in release mode.
pub fn build_driver() -> Result<PathBuf, Error> {
    build(&root(), &work_dir()?.join("current"))
}

/// `cargo xtask gate`: compares the current tree with the base commit
/// and with the last release.
pub fn gate(base: Option<&str>) -> Result<(), Error> {
    let root = root();
    let work = work_dir()?;
    let base = base_revision(&root, base)?;
    let release = last_release(&root)?;
    println!("gate: base {base}");
    match &release {
        Some((tag, commit)) => println!("gate: last release {tag} ({commit})"),
        None => println!("gate: no release yet"),
    }
    let current = build(&root, &work.join("current"))?;
    let formulas = root.join("bench/formulas");
    let (kind, enforce) = if cfg!(target_os = "linux") {
        if !cachegrind_available() {
            return Err("the gate needs Valgrind, which was not found; install it".into());
        }
        (Kind::Instructions, true)
    } else {
        println!(
            "gate: Cachegrind runs on Linux only. This is a wall-clock comparison, which only\n\
             warns; the authoritative gate runs in continuous integration."
        );
        (Kind::Time, false)
    };
    let mut comparisons = vec![Comparison {
        title: format!("against the base commit {}", short(&base)),
        revision: base,
        directory: "base",
        limits: match kind {
            Kind::Instructions => (TOTAL_LIMIT, FILE_LIMIT),
            Kind::Time => (TOTAL_TIME_LIMIT, FILE_TIME_LIMIT),
        },
    }];
    if let Some((tag, commit)) = release {
        comparisons.push(Comparison {
            title: format!("against the last release {tag} ({})", short(&commit)),
            revision: commit,
            directory: "release",
            limits: match kind {
                Kind::Instructions => (RELEASE_TOTAL_LIMIT, RELEASE_FILE_LIMIT),
                Kind::Time => (TOTAL_TIME_LIMIT, FILE_TIME_LIMIT),
            },
        });
    }
    let mut exceeded = Vec::new();
    for comparison in &comparisons {
        let source = extract(
            &root,
            &comparison.revision,
            &work.join(format!("{}-source", comparison.directory)),
        )?;
        let binary = build(&source, &work.join(comparison.directory))?;
        let found = compare(kind, &binary, &current, &formulas, &work, comparison)?;
        exceeded.extend(
            found
                .into_iter()
                .map(|line| format!("{}: {line}", comparison.title)),
        );
    }
    if exceeded.is_empty() {
        println!("\ngate: passed");
        Ok(())
    } else if enforce {
        Err(format!("gate: failed\n  {}", exceeded.join("\n  ")).into())
    } else {
        println!("\ngate: warning, not a failure (wall-clock times are noisy)");
        for line in exceeded {
            println!("  {line}");
        }
        Ok(())
    }
}

/// One comparison of the gate: the tree it compares with and the limits
/// that apply.
struct Comparison {
    title: String,
    revision: String,
    /// The directory of the work directory that the driver of the
    /// revision is built in.
    directory: &'static str,
    /// The limits in percent: the total of the unchanged formulas, and
    /// one file and pair.
    limits: (f64, f64),
}

/// Measures the driver of a revision against the current one, prints the
/// comparison and returns the limits it exceeds.
fn compare(
    kind: Kind,
    older: &Path,
    current: &Path,
    formulas: &Path,
    work: &Path,
    comparison: &Comparison,
) -> Result<Vec<String>, Error> {
    let (before, after) = measure_both(kind, older, current, formulas, work, None)?;

    // Which formulas convert to the same result in both trees.
    // A file or pair that the compared commit does not have is new: it
    // is reported and has no limit.
    let mut classes = BTreeMap::new();
    for cell in after.keys().filter(|cell| before.contains_key(*cell)) {
        let then = digests(older, formulas, cell)?;
        let now = digests(current, formulas, cell)?;
        classes.insert(cell.clone(), classify(&then, &now)?);
    }

    let subsets = measure_unchanged(kind, older, current, formulas, work, &classes)?;

    let mut limited = Vec::new();
    let mut reported = Vec::new();
    for (cell, now) in &after {
        let Some(then) = before.get(cell) else {
            println!(
                "gate: {} {} is new since the compared commit and has no limit",
                cell.file, cell.pair
            );
            continue;
        };
        let row = |note: String, then: &Measure, now: &Measure| Row {
            cell: cell.clone(),
            before: then.value,
            after: now.value,
            note,
        };
        match classes.get(cell) {
            Some(Class::Changed { changed, .. }) => {
                if let Some((then_kept, now_kept)) = subsets.get(cell) {
                    limited.push(row(
                        format!(
                            "{} of {} formulas unchanged",
                            now_kept.formulas, now.formulas
                        ),
                        then_kept,
                        now_kept,
                    ));
                }
                reported.push(row(
                    format!("output changed for {changed} of {} formulas", now.formulas),
                    then,
                    now,
                ));
            }
            _ => limited.push(row(String::new(), then, now)),
        }
    }
    let unit = match kind {
        Kind::Instructions => "instructions",
        Kind::Time => "time",
    };
    Ok(print_gate(
        &comparison.title,
        &limited,
        &reported,
        unit,
        comparison.limits,
    ))
}

/// The last release before the tree: the newest `v*` tag that `HEAD`
/// reaches, with its commit.
fn last_release(root: &Path) -> Result<Option<(String, String)>, Error> {
    let found = Command::new("git")
        .args([
            "describe",
            "--tags",
            "--abbrev=0",
            "--match",
            "v[0-9]*",
            "HEAD",
        ])
        .current_dir(root)
        .output()?;
    if !found.status.success() {
        return Ok(None);
    }
    let tag = String::from_utf8_lossy(&found.stdout).trim().to_owned();
    let commit = git(
        root,
        &["rev-parse", "--verify", &format!("{tag}^{{commit}}")],
    )?;
    Ok(Some((tag, commit)))
}

/// The abbreviated form of a commit hash.
pub fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

/// The unchanged formulas of each file with changed formulas, measured
/// as a file of their own in both trees.
fn measure_unchanged(
    kind: Kind,
    base_binary: &Path,
    current: &Path,
    formulas: &Path,
    work: &Path,
    classes: &BTreeMap<Cell, Class>,
) -> Result<BTreeMap<Cell, (Measure, Measure)>, Error> {
    let mut subsets: BTreeMap<Cell, (Measure, Measure)> = BTreeMap::new();
    let pairs: BTreeSet<&str> = classes.keys().map(|cell| cell.pair.as_str()).collect();
    for pair in pairs {
        let directory = work.join(format!("unchanged-{pair}"));
        if directory.exists() {
            fs::remove_dir_all(&directory).map_err(at(&directory))?;
        }
        fs::create_dir_all(&directory).map_err(at(&directory))?;
        for (cell, class) in classes.iter().filter(|(cell, _)| cell.pair == pair) {
            let Class::Changed { unchanged, .. } = class else {
                continue;
            };
            if unchanged.is_empty() {
                continue;
            }
            let text = read(&formulas.join(&cell.file))?;
            let lines: Vec<&str> = text.lines().collect();
            let kept: String = unchanged
                .iter()
                .filter_map(|index| lines.get(*index))
                .flat_map(|line| [*line, "\n"])
                .collect();
            // A file may lie in a directory of its own, as
            // `latex/typical.txt` does.
            let path = directory.join(&cell.file);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(at(parent))?;
            }
            fs::write(&path, kept).map_err(at(&path))?;
        }
        if fs::read_dir(&directory)
            .map_err(at(&directory))?
            .next()
            .is_none()
        {
            continue;
        }
        let (older, newer) =
            measure_both(kind, base_binary, current, &directory, work, Some(pair))?;
        for (cell, now) in newer {
            if let Some(then) = older.get(&cell) {
                subsets.insert(cell, (*then, now));
            }
        }
    }
    Ok(subsets)
}

/// What is measured.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Instructions,
    Time,
}

/// Measures the base and the current driver on a directory of formulas,
/// optionally for one pair only.
fn measure_both(
    kind: Kind,
    base: &Path,
    current: &Path,
    formulas: &Path,
    work: &Path,
    pair: Option<&str>,
) -> Result<(Measures, Measures), Error> {
    let keep = |mut measures: Measures| {
        measures.retain(|cell, _| pair.is_none_or(|pair| cell.pair == pair));
        measures
    };
    match kind {
        Kind::Instructions => Ok((
            instructions(base, formulas, work, pair)?,
            instructions(current, formulas, work, pair)?,
        )),
        Kind::Time => {
            // Interleave the runs so that drift of the machine affects both.
            let mut before = keep(wall_clock(base, formulas)?);
            let mut after = keep(wall_clock(current, formulas)?);
            for (older, binary) in [(&mut before, base), (&mut after, current)] {
                for (cell, measure) in keep(wall_clock(binary, formulas)?) {
                    if let Some(kept) = older.get_mut(&cell) {
                        kept.value = kept.value.min(measure.value);
                    }
                }
            }
            Ok((before, after))
        }
    }
}

/// How the results of the two trees compare for one file and pair.
#[derive(Debug, PartialEq, Eq)]
enum Class {
    /// Every formula converts to the same result.
    Unchanged,
    /// Some formulas convert differently. `unchanged` holds the
    /// positions of the others.
    Changed {
        changed: usize,
        unchanged: Vec<usize>,
    },
}

/// Compares the digests of the base tree with those of the current tree.
fn classify(base: &[String], current: &[String]) -> Result<Class, String> {
    if base.len() != current.len() {
        return Err(format!(
            "the trees convert {} and {} formulas of one file",
            base.len(),
            current.len()
        ));
    }
    let unchanged: Vec<usize> = (0..base.len())
        .filter(|&i| base.get(i) == current.get(i))
        .collect();
    Ok(if unchanged.len() == base.len() {
        Class::Unchanged
    } else {
        Class::Changed {
            changed: base.len() - unchanged.len(),
            unchanged,
        }
    })
}

/// The digests of the results of a file and pair, one per formula.
fn digests(binary: &Path, formulas: &Path, cell: &Cell) -> Result<Vec<String>, Error> {
    let text = output(
        Command::new(binary)
            .arg("digest")
            .arg(formulas)
            .arg(&cell.file)
            .arg(&cell.pair),
    )?;
    Ok(text.lines().map(str::to_owned).collect())
}

/// One line of the comparison: a file and pair, or the formulas of one
/// that convert the same in both trees.
struct Row {
    cell: Cell,
    before: f64,
    after: f64,
    note: String,
}

/// Prints the comparison and returns the limits that are exceeded. The
/// limited rows are held to `limits`, the reported rows are shown only.
fn print_gate(
    title: &str,
    limited: &[Row],
    reported: &[Row],
    unit: &str,
    (total_limit, file_limit): (f64, f64),
) -> Vec<String> {
    let shown = |value: f64| {
        if unit == "instructions" {
            grouped(value)
        } else {
            format!("{:.1} us", value * 1e6)
        }
    };
    let print = |rows: &[Row], limited: bool| {
        println!(
            "{:<24}{:<15}{:>16}{:>16}{:>9}",
            "file", "pair", "then", "now", "change"
        );
        for row in rows {
            let percent = change(row.before, row.after);
            let flag = if limited && percent > file_limit {
                "  over the limit"
            } else {
                ""
            };
            println!(
                "{:<24}{:<15}{:>16}{:>16}{percent:>+8.1}%{flag}  {}",
                row.cell.file,
                row.cell.pair,
                shown(row.before),
                shown(row.after),
                row.note
            );
        }
    };
    println!("\n=== {title} ===");
    println!("\n{unit} of one pass, then and now");
    println!("\nformulas with unchanged output (limits apply)\n");
    print(limited, true);
    let sum = |rows: &[Row]| {
        rows.iter()
            .fold((0.0, 0.0), |(b, a), row| (b + row.before, a + row.after))
    };
    let (before, after) = sum(limited);
    let percent = change(before, after);
    println!(
        "\ntotal change of unchanged formulas: {percent:+.2}% (limits {total_limit}% in total, \
         {file_limit}% per file and pair)"
    );
    if !reported.is_empty() {
        println!("\nfiles with changed output (reported, not limited)\n");
        print(reported, false);
        let (before, after) = sum(reported);
        println!(
            "\ntotal change of these files: {:+.2}%",
            change(before, after)
        );
    }
    violations(limited, unit, (total_limit, file_limit))
}

/// The limits that the rows exceed: each row's own, and the total.
fn violations(limited: &[Row], unit: &str, (total_limit, file_limit): (f64, f64)) -> Vec<String> {
    let mut exceeded = Vec::new();
    for row in limited {
        let percent = change(row.before, row.after);
        if percent > file_limit {
            exceeded.push(format!(
                "{} {}: {percent:+.1}% {unit}, limit {file_limit}%",
                row.cell.file, row.cell.pair
            ));
        }
    }
    let before: f64 = limited.iter().map(|row| row.before).sum();
    let after: f64 = limited.iter().map(|row| row.after).sum();
    let percent = change(before, after);
    if percent > total_limit {
        exceeded.push(format!(
            "all formulas with unchanged output: {percent:+.2}% {unit}, limit {total_limit}%"
        ));
    }
    exceeded
}

/// The directory for build output and extracted sources.
fn work_dir() -> Result<PathBuf, Error> {
    let work = root().join("target-bench");
    fs::create_dir_all(&work).map_err(at(&work))?;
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

pub fn git(root: &Path, arguments: &[&str]) -> Result<String, Error> {
    Ok(
        output(Command::new("git").args(arguments).current_dir(root))?
            .trim()
            .to_owned(),
    )
}

/// The commit the gate compares against: the one given, else the merge
/// base with `origin/dev`. A tree that is already part of `dev` or
/// `main` and has no uncommitted changes is compared with the commit
/// before it.
fn base_revision(root: &Path, given: Option<&str>) -> Result<String, Error> {
    if let Some(revision) = given {
        return git(
            root,
            &["rev-parse", "--verify", &format!("{revision}^{{commit}}")],
        );
    }
    let landed = ["origin/dev", "origin/main"].iter().any(|branch| {
        Command::new("git")
            .args(["merge-base", "--is-ancestor", "HEAD", branch])
            .current_dir(root)
            .status()
            .is_ok_and(|status| status.success())
    });
    let clean = git(root, &["status", "--porcelain"])?.is_empty();
    let base = if landed && clean {
        git(root, &["rev-parse", "--verify", "HEAD^1"])
    } else {
        git(root, &["merge-base", "HEAD", "origin/dev"])
    };
    base.map_err(|error| {
        format!("cannot find the base commit ({error}); give one with --base").into()
    })
}

/// Reads a file, naming it in the error.
fn read(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(at(path))
}

/// Turns an error of a file operation into one that names the path.
fn at(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |error| format!("{}: {error}", path.display()).into()
}

/// Writes the files of a commit into an empty directory, and makes sure
/// it contains the benchmark driver.
fn extract(root: &Path, revision: &str, directory: &Path) -> Result<PathBuf, Error> {
    if directory.exists() {
        fs::remove_dir_all(directory).map_err(at(directory))?;
    }
    fs::create_dir_all(directory).map_err(at(directory))?;
    let mut archive = Command::new("git")
        .args(["archive", "--format=tar", revision])
        .current_dir(root)
        .stdout(Stdio::piped())
        .spawn()?;
    let status = Command::new("tar")
        .args(["-x", "-m", "-C"])
        .arg(directory)
        .stdin(archive.stdout.take().ok_or("no archive output")?)
        .status()?;
    if !archive.wait()?.success() || !status.success() {
        return Err(format!("cannot extract {revision}").into());
    }
    // A commit whose driver lacks a command the gate uses is measured
    // with the current driver, which uses only the engine's public
    // interface.
    let driver = fs::read_to_string(directory.join("bench/src/main.rs")).unwrap_or_default();
    if !driver.contains(DRIVER_COMMANDS_MARKER) {
        if directory.join("bench/src").exists() {
            fs::remove_dir_all(directory.join("bench/src"))
                .map_err(at(&directory.join("bench/src")))?;
        }
        copy_directory(&root.join("bench/src"), &directory.join("bench/src"))?;
        fs::copy(
            root.join("bench/Cargo.toml"),
            directory.join("bench/Cargo.toml"),
        )?;
        let manifest = directory.join("Cargo.toml");
        let text = fs::read_to_string(&manifest).map_err(at(&manifest))?;
        if !text.contains("\"bench\"") {
            let text = text.replacen("members = [", "members = [\"bench\", ", 1);
            fs::write(manifest, text)?;
        }
    }
    Ok(directory.to_owned())
}

fn copy_directory(from: &Path, to: &Path) -> Result<(), Error> {
    fs::create_dir_all(to).map_err(at(to))?;
    for entry in fs::read_dir(from).map_err(at(from))? {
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
pub fn wall_clock(binary: &Path, formulas: &Path) -> Result<Measures, Error> {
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
fn instructions(
    binary: &Path,
    formulas: &Path,
    work: &Path,
    only_pair: Option<&str>,
) -> Result<Measures, Error> {
    let listing = output(Command::new(binary).arg("list").arg(formulas))?;
    let mut cells = Vec::new();
    for line in listing.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [file, pair, count] = fields.as_slice() else {
            return Err(format!("unexpected driver output: {line}").into());
        };
        if only_pair.is_none_or(|only| only == *pair) {
            cells.push((
                Cell {
                    file: (*file).to_owned(),
                    pair: (*pair).to_owned(),
                },
                count.parse::<u32>()?,
            ));
        }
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
pub fn grouped(number: f64) -> String {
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
    let _ = write!(table, "{:<24}{:>9}", "file", "formulas");
    for pair in &pairs {
        let _ = write!(table, "{pair:>16}");
    }
    table.push('\n');
    for file in files_of(times) {
        let formulas = pairs.first().and_then(|pair| find(times, file, pair));
        let _ = write!(table, "{file:<24}{:>9}", formulas.map_or(0, |m| m.formulas));
        for pair in &pairs {
            let rate = find(times, file, pair).map_or(0.0, |m| f64::from(m.formulas) / m.value);
            let _ = write!(table, "{:>16}", grouped(rate));
        }
        table.push('\n');
    }
    let _ = write!(table, "{:<24}{:>9}", "all files", total_formulas(times));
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

/// The formulas of all files, each file counted once.
fn total_formulas(measures: &Measures) -> u32 {
    files_of(measures)
        .into_iter()
        .filter_map(|file| measures.iter().find(|(cell, _)| cell.file == file))
        .map(|(_, m)| m.formulas)
        .sum()
}

/// Instructions of one pass, per file and in total.
fn instruction_table(counts: &Measures) -> String {
    let pairs = pairs_of(counts);
    let mut table = String::from("instructions executed by one pass (Cachegrind)\n\n");
    let _ = write!(table, "{:<24}", "file");
    for pair in &pairs {
        let _ = write!(table, "{pair:>16}");
    }
    table.push('\n');
    for file in files_of(counts) {
        let _ = write!(table, "{file:<24}");
        for pair in &pairs {
            let cell =
                find(counts, file, pair).map_or_else(|| "-".to_owned(), |m| grouped(m.value));
            let _ = write!(table, "{cell:>16}");
        }
        table.push('\n');
    }
    let _ = write!(table, "{:<24}", "all files");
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

    fn digests(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn identical_digests_are_unchanged() {
        let same = digests(&["a", "b"]);
        assert_eq!(classify(&same, &same), Ok(Class::Unchanged));
        assert_eq!(classify(&[], &[]), Ok(Class::Unchanged));
    }

    #[test]
    fn different_digests_are_changed_and_keep_the_others() {
        let class = classify(
            &digests(&["a", "b", "c", "d"]),
            &digests(&["a", "x", "c", "y"]),
        );
        assert_eq!(
            class,
            Ok(Class::Changed {
                changed: 2,
                unchanged: vec![0, 2]
            })
        );
        let all = classify(&digests(&["a"]), &digests(&["b"]));
        assert_eq!(
            all,
            Ok(Class::Changed {
                changed: 1,
                unchanged: vec![]
            })
        );
    }

    #[test]
    fn different_formula_counts_are_an_error() {
        assert!(classify(&digests(&["a"]), &digests(&["a", "b"])).is_err());
    }

    fn row(file: &str, before: f64, after: f64) -> Row {
        Row {
            cell: Cell {
                file: file.to_owned(),
                pair: "mathml-latex".to_owned(),
            },
            before,
            after,
            note: String::new(),
        }
    }

    #[test]
    fn limits_apply_to_rows_and_to_their_total() {
        let limits = (1.0, 3.0);
        // Within both limits.
        let fine = [row("a.txt", 1000.0, 1020.0), row("b.txt", 1000.0, 1000.0)];
        assert_eq!(
            violations(&fine, "instructions", limits),
            Vec::<String>::new()
        );
        // One row over its limit, and the total within.
        let one = [
            row("a.txt", 1000.0, 1040.0),
            row("b.txt", 100_000.0, 100_000.0),
        ];
        let found = violations(&one, "instructions", limits);
        assert_eq!(found.len(), 1);
        assert!(found.iter().all(|line| line.starts_with("a.txt")));
        // Every row within its limit and the total over.
        let spread = [row("a.txt", 1000.0, 1025.0), row("b.txt", 1000.0, 1025.0)];
        let found = violations(&spread, "instructions", limits);
        assert_eq!(found.len(), 1);
        assert!(found.iter().all(|line| line.starts_with("all formulas")));
        // Fewer instructions never fail.
        assert_eq!(
            violations(&[row("a.txt", 1000.0, 10.0)], "instructions", limits),
            Vec::<String>::new()
        );
    }
}
