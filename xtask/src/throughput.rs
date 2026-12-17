//! `cargo xtask throughput`: the formulas converted per second that the
//! project publishes, and the speed sentence of the README made from them.
//!
//! The measurement runs in continuous integration on a GitHub-hosted
//! runner: the benchmark driver, built in release mode, converts each file
//! of the benchmark set in several runs, and so do the installed wheel
//! through `mathconv.convert`, one formula per call, and through
//! `Converter.convert_batch`, and the npm package under Node.js through
//! `convert` and `Converter.convertBatch`. The result is a small JSON file with the
//! median and the slowest and fastest run of each file and pair, and of
//! the whole set, and a Markdown table for the job summary. A release
//! commits the file of the commit it releases as `bench/throughput.json`,
//! and the README and the release notes state its figures.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::bench::{self, git, grouped, short};
use crate::{Error, replace_marked, root};

/// The runs of each measurement, unless `--runs` says otherwise.
const RUNS: usize = 5;
/// The committed measurement that the README states.
pub const FILE: &str = "bench/throughput.json";
const README: &str = "README.md";
const SPEED_START: &str = "<!-- speed:start -->";
const SPEED_END: &str = "<!-- speed:end -->";
/// The page of the user guide that explains the published figures.
const DOCUMENT: &str = "https://mathconv.dev/docs/guide/performance/";
/// The pair of the figures that the README and the release notes state.
const HEADLINE_PAIR: &str = "mathml-latex";
/// The file entry of the whole benchmark set.
const WHOLE_SET: &str = "all";

const USAGE: &str = "\
usage: cargo xtask throughput [--runs <n>] [--python <interpreter>] [--node <package>]
                              [--runner <label>] [--output <file>] [--summary <file>]
       cargo xtask throughput --readme";

/// A measurement of the benchmark set.
#[derive(Debug, Serialize, Deserialize)]
pub struct Throughput {
    /// The commit measured.
    pub commit: String,
    /// The day of the measurement, `YYYY-MM-DD` in UTC.
    pub date: String,
    /// The machine: the kind of runner and its processor.
    pub runner: String,
    pub runs: usize,
    pub measures: Vec<Rate>,
}

/// Formulas per second of one way of converting one file, or the whole
/// set, with one pair of formats.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rate {
    /// `rust` for the core, `python` for the installed wheel, `node` for
    /// the npm package under Node.js.
    pub engine: String,
    /// The call: `convert` or `convert_batch`.
    pub call: String,
    /// The file name, or `all` for the whole benchmark set.
    pub file: String,
    pub pair: String,
    pub formulas: u32,
    /// The median of the runs.
    pub median: f64,
    /// The slowest run.
    pub low: f64,
    /// The fastest run.
    pub high: f64,
}

/// The time of one pass over a file in each run.
struct Timing {
    engine: &'static str,
    call: String,
    file: String,
    pair: String,
    formulas: u32,
    seconds: Vec<f64>,
}

pub fn run(arguments: &[String]) -> Result<(), Error> {
    if let [flag] = arguments
        && flag == "--readme"
    {
        return update_readme();
    }
    let mut runs = RUNS;
    let mut python = None;
    let mut node = None;
    let mut runner = String::from("this machine");
    let mut output = root().join("target/throughput.json");
    let mut summary = None;
    let mut rest = arguments.iter();
    while let Some(flag) = rest.next() {
        let value = rest.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--runs" => runs = value.parse().map_err(|_| USAGE)?,
            "--python" => python = Some(value.clone()),
            "--node" => node = Some(value.clone()),
            "--runner" => runner.clone_from(value),
            "--output" => output = value.into(),
            "--summary" => summary = Some(value.clone()),
            _ => return Err(USAGE.into()),
        }
    }
    if runs == 0 {
        return Err(USAGE.into());
    }
    let root = root();
    let formulas = root.join("bench/formulas");
    let driver = bench::build_driver()?;
    let mut timings = rust_timings(&driver, &formulas, runs)?;
    if let Some(python) = &python {
        let script = root.join("bench/python/throughput.py");
        let mut command = Command::new(python);
        command.arg("-I").arg(script);
        timings.extend(script_timings("python", command, &formulas, runs)?);
    }
    if let Some(package) = &node {
        let mut command = Command::new("node");
        command
            .arg(root.join("bench/js/throughput.mjs"))
            .arg(package);
        timings.extend(script_timings("node", command, &formulas, runs)?);
    }
    let throughput = Throughput {
        commit: git(&root, &["rev-parse", "HEAD"])?,
        date: crate::release::today(),
        runner: with_processor(&runner),
        runs,
        measures: rates(&timings),
    };
    fs::write(&output, serde_json::to_string_pretty(&throughput)? + "\n")?;
    let table = markdown(&throughput);
    print!("{table}");
    if let Some(summary) = summary {
        let mut text = fs::read_to_string(&summary).unwrap_or_default();
        text.push_str(&table);
        fs::write(summary, text)?;
    }
    Ok(())
}

/// The driver's best time of one pass over each file with each pair, in
/// each of `runs` runs of the driver.
fn rust_timings(driver: &Path, formulas: &Path, runs: usize) -> Result<Vec<Timing>, Error> {
    let mut timings: Vec<Timing> = Vec::new();
    for _ in 0..runs {
        for (cell, measure) in bench::wall_clock(driver, formulas)? {
            match timings
                .iter_mut()
                .find(|timing| timing.file == cell.file && timing.pair == cell.pair)
            {
                Some(timing) => timing.seconds.push(measure.value),
                None => timings.push(Timing {
                    engine: "rust",
                    call: "convert".to_owned(),
                    file: cell.file,
                    pair: cell.pair,
                    formulas: measure.formulas,
                    seconds: vec![measure.value],
                }),
            }
        }
    }
    Ok(timings)
}

/// One line of the throughput scripts of the packages.
#[derive(Deserialize)]
struct ScriptLine {
    call: String,
    file: String,
    pair: String,
    formulas: u32,
    seconds: Vec<f64>,
}

/// The times of a package, measured by its throughput script, which
/// `command` runs with the number of runs and the formula directory as
/// its last arguments.
fn script_timings(
    engine: &'static str,
    mut command: Command,
    formulas: &Path,
    runs: usize,
) -> Result<Vec<Timing>, Error> {
    let result = command.arg(runs.to_string()).arg(formulas).output()?;
    if !result.status.success() {
        return Err(format!(
            "the throughput script of the {engine} package failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        )
        .into());
    }
    String::from_utf8_lossy(&result.stdout)
        .lines()
        .map(|line| {
            let line: ScriptLine = serde_json::from_str(line)?;
            Ok(Timing {
                engine,
                call: line.call,
                file: line.file,
                pair: line.pair,
                formulas: line.formulas,
                seconds: line.seconds,
            })
        })
        .collect()
}

/// The rates of each timing, and of the whole set for each engine, call
/// and pair. A run of the whole set is the sum of the times of its files
/// in that run.
fn rates(timings: &[Timing]) -> Vec<Rate> {
    let mut rates: Vec<Rate> = timings
        .iter()
        .map(|timing| rate(timing, &timing.file, timing.formulas, &timing.seconds))
        .collect();
    let mut groups: Vec<(&str, &str, &str)> = timings
        .iter()
        .map(|t| (t.engine, t.call.as_str(), t.pair.as_str()))
        .collect();
    groups.dedup();
    groups.sort_unstable();
    groups.dedup();
    for (engine, call, pair) in groups {
        let members: Vec<&Timing> = timings
            .iter()
            .filter(|t| t.engine == engine && t.call == call && t.pair == pair)
            .collect();
        let runs = members.iter().map(|t| t.seconds.len()).min().unwrap_or(0);
        let seconds: Vec<f64> = (0..runs)
            .map(|run| {
                members
                    .iter()
                    .filter_map(|t| t.seconds.get(run))
                    .sum::<f64>()
            })
            .collect();
        let formulas = members.iter().map(|t| t.formulas).sum();
        if let Some(first) = members.first() {
            rates.push(rate(first, WHOLE_SET, formulas, &seconds));
        }
    }
    rates
}

/// The rate of `formulas` formulas converted in each of the times given.
fn rate(timing: &Timing, file: &str, formulas: u32, seconds: &[f64]) -> Rate {
    let mut per_second: Vec<f64> = seconds
        .iter()
        .map(|seconds| f64::from(formulas) / seconds)
        .collect();
    per_second.sort_by(f64::total_cmp);
    let middle = per_second.len() / 2;
    let median = if per_second.len() % 2 == 1 {
        per_second.get(middle).copied().unwrap_or(0.0)
    } else {
        let below = per_second
            .get(middle.wrapping_sub(1))
            .copied()
            .unwrap_or(0.0);
        let above = per_second.get(middle).copied().unwrap_or(0.0);
        f64::midpoint(below, above)
    };
    Rate {
        engine: timing.engine.to_owned(),
        call: timing.call.clone(),
        file: file.to_owned(),
        pair: timing.pair.clone(),
        formulas,
        median,
        low: per_second.first().copied().unwrap_or(0.0),
        high: per_second.last().copied().unwrap_or(0.0),
    }
}

/// The label of the runner, such as `a GitHub-hosted ubuntu-latest
/// runner`, with the model of its processor where the system names it.
fn with_processor(runner: &str) -> String {
    let model = fs::read_to_string("/proc/cpuinfo").ok().and_then(|info| {
        info.lines()
            .find_map(|line| line.strip_prefix("model name"))
            .and_then(|rest| rest.split_once(':'))
            .map(|(_, model)| model.trim().to_owned())
    });
    match model {
        Some(model) => format!("{runner} ({model})"),
        None => runner.to_owned(),
    }
}

/// The ways of converting, in the order of the table: engine, call and
/// the heading of its columns.
const CALLS: [(&str, &str, &str); 5] = [
    ("rust", "convert", "Rust core"),
    ("python", "convert", "`mathconv.convert`"),
    ("python", "convert_batch", "`Converter.convert_batch`"),
    ("node", "convert", "Node.js `convert`"),
    ("node", "convert_batch", "Node.js `Converter.convertBatch`"),
];

/// The Markdown table of a measurement, for the job summary.
fn markdown(throughput: &Throughput) -> String {
    let mut pairs: Vec<&str> = throughput
        .measures
        .iter()
        .map(|m| m.pair.as_str())
        .collect();
    pairs.sort_unstable();
    pairs.dedup();
    let mut files: Vec<(&str, u32)> = throughput
        .measures
        .iter()
        .filter(|m| m.file != WHOLE_SET)
        .map(|m| (m.file.as_str(), m.formulas))
        .collect();
    files.sort_unstable();
    files.dedup_by_key(|(file, _)| *file);
    let columns: Vec<(&str, &str, &str, &str)> = CALLS
        .iter()
        .filter(|(engine, call, _)| {
            throughput
                .measures
                .iter()
                .any(|m| m.engine == *engine && m.call == *call)
        })
        .flat_map(|&(engine, call, heading)| {
            pairs.iter().map(move |pair| (engine, call, heading, *pair))
        })
        .collect();
    let mut table = format!(
        "## Throughput\n\nFormulas converted per second on one core of {}, at {} on {}: \
         the median of {} runs, with the slowest and the fastest run below it.\n\n",
        throughput.runner,
        short(&throughput.commit),
        throughput.date,
        throughput.runs
    );
    table.push_str("| File | Formulas |");
    for (_, _, heading, pair) in &columns {
        let _ = write!(table, " {heading}, {} |", pair.replace('-', " to "));
    }
    table.push_str("\n| --- | ---: |");
    for _ in &columns {
        table.push_str(" ---: |");
    }
    table.push('\n');
    let total: u32 = files.iter().map(|(_, formulas)| formulas).sum();
    for (file, formulas) in files.iter().copied().chain([(WHOLE_SET, total)]) {
        let name = if file == WHOLE_SET { "whole set" } else { file };
        let _ = write!(table, "| {name} | {} |", grouped(f64::from(formulas)));
        for (engine, call, _, pair) in &columns {
            let found = throughput.measures.iter().find(|m| {
                m.engine == *engine && m.call == *call && m.file == file && m.pair == *pair
            });
            match found {
                Some(m) => {
                    let _ = write!(
                        table,
                        " {} <br> {} to {} |",
                        grouped(m.median),
                        grouped(m.low),
                        grouped(m.high)
                    );
                }
                None => table.push_str(" - |"),
            }
        }
        table.push('\n');
    }
    table
}

/// A rate for a reader: two significant digits, in millions from a
/// million on.
pub fn rounded(rate: f64) -> String {
    if rate >= 1e6 {
        format!("{:.1} million", rate / 1e6)
    } else {
        let mut magnitude = 1.0;
        while rate / magnitude >= 100.0 {
            magnitude *= 10.0;
        }
        grouped((rate / magnitude).round() * magnitude)
    }
}

/// The committed measurement.
pub fn committed() -> Result<Throughput, Error> {
    read(&root())
}

/// The measurement committed in the tree at `tree`.
pub fn read(tree: &Path) -> Result<Throughput, Error> {
    let text = fs::read_to_string(tree.join(FILE))
        .map_err(|error| format!("cannot read {FILE}: {error}"))?;
    Ok(serde_json::from_str(&text)?)
}

/// The files of typical formulas of each source format, with what they
/// hold: for MathML the real formulas of up to 60 elements, of which real
/// documents are almost entirely made.
pub const TYPICAL: [(&str, &[&str], &str); 3] = [
    (
        "mathml",
        &["tokens-small.txt", "scripts.txt", "rows.txt"],
        "the real formulas of up to 60 elements",
    ),
    (
        "latex",
        &["latex/typical.txt"],
        "the real formulas of 8 to 160 characters",
    ),
    (
        "text",
        &["text/typical.txt"],
        "the text that the typical LaTeX formulas convert to",
    ),
];

/// The rate at which `engine` converts the typical formulas with `call`
/// for the pair of formats `pair`, such as `mathml-latex`: all their
/// formulas divided by the time the median rate of each file gives it.
pub fn typical_rate(
    throughput: &Throughput,
    engine: &str,
    call: &str,
    pair: &str,
) -> Result<f64, Error> {
    let files = TYPICAL
        .iter()
        .find(|(source, _, _)| pair.split_once('-').is_some_and(|(s, _)| s == *source))
        .map(|(_, files, _)| *files)
        .ok_or_else(|| format!("no typical formulas are named for the pair {pair}"))?;
    let (formulas, seconds) = files
        .iter()
        .try_fold((0.0, 0.0), |(formulas, seconds), file| {
            let rate = throughput
                .measures
                .iter()
                .find(|m| m.engine == engine && m.call == call && m.file == *file && m.pair == pair)
                .ok_or_else(|| format!("{FILE} has no rate of {engine} {call} for {file}"))?;
            let count = f64::from(rate.formulas);
            Ok::<_, String>((formulas + count, seconds + count / rate.median))
        })?;
    Ok(formulas / seconds)
}

/// The rate over the whole set at which `engine` converts the pair of
/// formats `pair` with `call`.
pub fn whole_set_rate(
    throughput: &Throughput,
    engine: &str,
    call: &str,
    pair: &str,
) -> Result<f64, Error> {
    throughput
        .measures
        .iter()
        .find(|m| m.engine == engine && m.call == call && m.file == WHOLE_SET && m.pair == pair)
        .map(|m| m.median)
        .ok_or_else(|| format!("{FILE} has no rate of {engine} {call} over the whole set").into())
}

/// The figures the README states: the typical formulas through
/// `Converter.convert_batch` and through the Rust core.
fn headline(throughput: &Throughput) -> Result<(f64, f64), Error> {
    Ok((
        typical_rate(throughput, "python", "convert_batch", HEADLINE_PAIR)?,
        typical_rate(throughput, "rust", "convert", HEADLINE_PAIR)?,
    ))
}

/// The speed sentence of the README.
fn readme_sentence(throughput: &Throughput) -> Result<String, Error> {
    let (batch, core) = headline(throughput)?;
    Ok(format!(
        "about {} typical formulas a second through `convert_batch`, {} in the Rust core, on \
         one core of a GitHub-hosted runner ([measured]({DOCUMENT}) on {})",
        rounded(batch),
        rounded(core),
        throughput.date
    ))
}

/// The paragraph of the release notes that states the committed speed.
pub fn release_notes_paragraph() -> Result<String, Error> {
    notes_paragraph(&committed()?)
}

/// The paragraph of the release notes that states the speed of a
/// measurement: MathML to LaTeX, then LaTeX to LaTeX.
fn notes_paragraph(throughput: &Throughput) -> Result<String, Error> {
    let rates = |pair: &str| -> Result<[String; 4], Error> {
        Ok([
            grouped(typical_rate(throughput, "python", "convert_batch", pair)?),
            grouped(typical_rate(throughput, "rust", "convert", pair)?),
            grouped(whole_set_rate(throughput, "python", "convert_batch", pair)?),
            grouped(whole_set_rate(throughput, "rust", "convert", pair)?),
        ])
    };
    let [batch, core, whole_batch, whole_core] = rates(HEADLINE_PAIR)?;
    let [latex_batch, latex_core, latex_whole_batch, latex_whole_core] = rates("latex-latex")?;
    Ok(format!(
        "Measured speed, MathML to LaTeX on one core of {}: {batch} typical formulas a second \
         through `Converter.convert_batch` and {core} in the Rust core; over the whole benchmark \
         set, with its large and stress formulas, {whole_batch} and {whole_core}. LaTeX to \
         LaTeX: {latex_batch} and {latex_core} typical formulas a second, and {latex_whole_batch} \
         and {latex_whole_core} over the whole set of LaTeX formulas (commit {}, {}).\n",
        throughput.runner,
        short(&throughput.commit),
        throughput.date
    ))
}

/// Rewrites the speed sentence of the README from the committed
/// measurement.
pub fn update_readme() -> Result<(), Error> {
    let path = root().join(README);
    let text = fs::read_to_string(&path)?;
    let sentence = readme_sentence(&committed()?)?;
    fs::write(
        path,
        replace_marked(&text, SPEED_START, SPEED_END, &sentence)?,
    )?;
    Ok(())
}

/// The check of `cargo xtask check`: the README states the committed
/// measurement.
pub fn check_readme() -> Result<(), Error> {
    let text = fs::read_to_string(root().join(README))?;
    let sentence = readme_sentence(&committed()?)?;
    if replace_marked(&text, SPEED_START, SPEED_END, &sentence)? == text {
        Ok(())
    } else {
        Err(format!(
            "the speed sentence of {README} differs from {FILE}; run `cargo xtask throughput --readme`"
        )
        .into())
    }
}

/// Downloads the measurement of `commit` from the `throughput` artifact
/// of its `wheels` workflow run and writes it to `bench/throughput.json`.
pub fn fetch(commit: &str) -> Result<(), Error> {
    let root = root();
    let runs = git_hub(&[
        "run",
        "list",
        "--workflow",
        "wheels.yml",
        "--commit",
        commit,
        "--status",
        "success",
        "--json",
        "databaseId",
        "--jq",
        ".[0].databaseId",
    ])?;
    let run = runs.trim();
    if run.is_empty() || run == "null" {
        return Err(format!(
            "no successful run of the wheels workflow for {commit}; push it and wait for the run"
        )
        .into());
    }
    let directory = root.join("target/throughput-download");
    if directory.exists() {
        fs::remove_dir_all(&directory)?;
    }
    git_hub(&[
        "run",
        "download",
        run,
        "--name",
        "throughput",
        "--dir",
        &directory.to_string_lossy(),
    ])?;
    let text = fs::read_to_string(directory.join("throughput.json"))?;
    let throughput: Throughput = serde_json::from_str(&text)?;
    if throughput.commit != commit {
        return Err(format!(
            "the downloaded measurement is of {}, not of {commit}",
            throughput.commit
        )
        .into());
    }
    fs::write(root.join(FILE), text)?;
    Ok(())
}

/// Runs the GitHub command-line tool in the repository and returns its
/// output.
fn git_hub(arguments: &[&str]) -> Result<String, Error> {
    let result = Command::new("gh")
        .args(arguments)
        .current_dir(root())
        .output()
        .map_err(|error| format!("cannot run gh, the GitHub command-line tool: {error}"))?;
    if !result.status.success() {
        return Err(format!(
            "gh {} failed: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&result.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timing(file: &str, formulas: u32, seconds: &[f64]) -> Timing {
        Timing {
            engine: "rust",
            call: "convert".to_owned(),
            file: file.to_owned(),
            pair: "mathml-latex".to_owned(),
            formulas,
            seconds: seconds.to_vec(),
        }
    }

    #[test]
    fn release_notes_state_mathml_and_latex_to_latex() {
        let mut measures = Vec::new();
        for (pair, files) in [
            (
                "mathml-latex",
                &["tokens-small.txt", "scripts.txt", "rows.txt"][..],
            ),
            ("latex-latex", &["latex/typical.txt"][..]),
        ] {
            for (engine, call) in [("rust", "convert"), ("python", "convert_batch")] {
                for file in files.iter().copied().chain([WHOLE_SET]) {
                    measures.push(Rate {
                        engine: engine.to_owned(),
                        call: call.to_owned(),
                        file: file.to_owned(),
                        pair: pair.to_owned(),
                        formulas: 10,
                        median: if pair == "latex-latex" {
                            2000.0
                        } else {
                            1000.0
                        },
                        low: 0.0,
                        high: 0.0,
                    });
                }
            }
        }
        let throughput = Throughput {
            commit: "0123456789abcdef".to_owned(),
            date: "2026-12-07".to_owned(),
            runner: "a runner".to_owned(),
            runs: 1,
            measures,
        };
        let paragraph = notes_paragraph(&throughput).unwrap();
        assert!(
            paragraph.starts_with("Measured speed, MathML to LaTeX on one core of a runner: 1,000")
        );
        assert!(paragraph.contains("LaTeX to LaTeX: 2,000 and 2,000 typical formulas a second"));
        assert!(paragraph.ends_with("(commit 0123456789ab, 2026-12-07).\n"));
    }

    #[test]
    fn rounds_rates_to_two_digits() {
        assert_eq!(rounded(412_345.0), "410,000");
        assert_eq!(rounded(98_765.0), "99,000");
        assert_eq!(rounded(1_234_567.0), "1.2 million");
    }

    #[test]
    fn rates_take_the_median_and_the_extreme_runs() {
        let rates = rates(&[
            timing("a.txt", 100, &[1.0, 0.5, 2.0]),
            timing("b.txt", 100, &[1.0, 1.0, 1.0]),
        ]);
        let a = rates.iter().find(|r| r.file == "a.txt").unwrap();
        assert_eq!((a.median, a.low, a.high), (100.0, 50.0, 200.0));
        // The whole set adds the times of each run: 2.0, 1.5 and 3.0 s.
        let all = rates.iter().find(|r| r.file == WHOLE_SET).unwrap();
        assert_eq!(all.formulas, 200);
        assert_eq!(all.median, 100.0);
        assert_eq!(all.high, 200.0 / 1.5);
    }
}
