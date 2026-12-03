//! `cargo xtask throughput`: the formulas converted per second that the
//! project publishes.
//!
//! The measurement runs in continuous integration on a GitHub-hosted
//! runner: the benchmark driver, built in release mode, converts each file
//! of the benchmark set in several runs, and so does the installed wheel
//! through `mathconv.convert`, one formula per call, and through
//! `Converter.convert_batch`. The result is a small JSON file with the
//! median and the slowest and fastest run of each file and pair, and of
//! the whole set, and a Markdown table for the job summary.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::bench::{self, git, grouped, short};
use crate::{Error, root};

/// The runs of each measurement, unless `--runs` says otherwise.
const RUNS: usize = 5;
/// The file entry of the whole benchmark set.
const WHOLE_SET: &str = "all";

const USAGE: &str = "\
usage: cargo xtask throughput [--runs <n>] [--python <interpreter>] [--runner <label>]
                              [--output <file>] [--summary <file>]";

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
    /// `rust` for the core, `python` for the installed package.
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
    let mut runs = RUNS;
    let mut python = None;
    let mut runner = String::from("this machine");
    let mut output = root().join("target/throughput.json");
    let mut summary = None;
    let mut rest = arguments.iter();
    while let Some(flag) = rest.next() {
        let value = rest.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--runs" => runs = value.parse().map_err(|_| USAGE)?,
            "--python" => python = Some(value.clone()),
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
        timings.extend(python_timings(python, &formulas, runs)?);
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

/// One line of `bench/python/throughput.py`.
#[derive(Deserialize)]
struct PythonLine {
    call: String,
    file: String,
    pair: String,
    formulas: u32,
    seconds: Vec<f64>,
}

/// The times of the installed package, measured by
/// `bench/python/throughput.py` with the interpreter given.
fn python_timings(python: &str, formulas: &Path, runs: usize) -> Result<Vec<Timing>, Error> {
    let script = root().join("bench/python/throughput.py");
    let result = Command::new(python)
        .arg("-I")
        .arg(&script)
        .arg(runs.to_string())
        .arg(formulas)
        .output()?;
    if !result.status.success() {
        return Err(format!(
            "{} failed: {}",
            script.display(),
            String::from_utf8_lossy(&result.stderr).trim()
        )
        .into());
    }
    String::from_utf8_lossy(&result.stdout)
        .lines()
        .map(|line| {
            let line: PythonLine = serde_json::from_str(line)?;
            Ok(Timing {
                engine: "python",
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
const CALLS: [(&str, &str, &str); 3] = [
    ("rust", "convert", "Rust core"),
    ("python", "convert", "`mathconv.convert`"),
    ("python", "convert_batch", "`Converter.convert_batch`"),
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
        let target = match *pair {
            "mathml-latex" => "LaTeX",
            other => other.trim_start_matches("mathml-"),
        };
        let _ = write!(table, " {heading}, {target} |");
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
