//! Corpus evaluation: converts every formula of a corpus for every
//! source-to-target pair the engine supports and reports how well the
//! conversions went.
//!
//! The public corpus is pinned by commit and checksum. Its coverage table
//! is written into the README between two marker comments, and
//! `--check` fails when the README differs from a fresh evaluation.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::io::BufRead as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mathconv::{Converter, Source, Target, Workspace};
use serde::Deserialize;

use crate::{Error, download, root};

/// Commit of the Hugging Face dataset `viktor-shcherb/mathconv-corpus`
/// that `data/formulas.jsonl` comes from.
const REVISION: &str = "056e950092ba3379ef8a938e7abe668b61a7d356";
const SHA256: &str = "34649757c638d1e58a916a60d8593671fb7231b3988494698c565b9f1bc624ab";

const DATASET_URL: &str = "https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus";
const README: &str = "README.md";
const TABLE_START: &str = "<!-- coverage:start -->";
const TABLE_END: &str = "<!-- coverage:end -->";

/// Formulas converted together; the unit of the timing measurement.
const CHUNK: usize = 2048;
/// Failure signatures listed per pair.
const SIGNATURES_SHOWN: usize = 20;

/// What `cargo xtask eval` is asked to do.
pub enum Mode {
    /// Evaluate the pinned corpus and write the README table.
    Update,
    /// Evaluate the pinned corpus and fail if the README table differs.
    Check,
    /// Evaluate a local corpus file and print the scorecard.
    File(PathBuf),
}

/// The columns of the README table. A further measurement is one more
/// entry here.
const COLUMNS: &[Column] = &[
    Column {
        header: "Source",
        right: false,
        cell: |pair| pair.source.to_owned(),
    },
    Column {
        header: "Target",
        right: false,
        cell: |pair| pair.target.to_owned(),
    },
    Column {
        header: "Formulas evaluated",
        right: true,
        cell: |pair| pair.total.formulas.to_string(),
    },
    Column {
        header: "Converted without fallback",
        right: true,
        cell: |pair| percent(pair.total.clean, pair.total.formulas),
    },
];

struct Column {
    header: &'static str,
    right: bool,
    cell: fn(&Pair) -> String,
}

/// One row of a corpus file; other fields are ignored.
#[derive(Deserialize)]
struct Formula {
    id: String,
    mathml: String,
    source: String,
}

/// Counts of the formulas of one group.
#[derive(Default)]
struct Tally {
    formulas: u64,
    /// Formulas converted with no fallback at all.
    clean: u64,
    /// Formulas with at least one fallback of the code, by code.
    codes: BTreeMap<&'static str, u64>,
}

impl Tally {
    fn add(&mut self, codes: &[(&'static str, &str)]) {
        self.formulas += 1;
        if codes.is_empty() {
            self.clean += 1;
        }
        let mut last = None;
        for (code, _) in codes {
            if last != Some(code) {
                *self.codes.entry(code).or_default() += 1;
                last = Some(code);
            }
        }
    }
}

/// The results of one source-to-target pair.
struct Pair {
    source: &'static str,
    target: &'static str,
    total: Tally,
    by_source: BTreeMap<String, Tally>,
    /// Formulas with a fallback signature: its count and one formula id.
    signatures: HashMap<(&'static str, String), (u64, String)>,
    /// Time spent converting; zero when it was not measured.
    elapsed: Duration,
}

/// Runs the evaluation the mode asks for.
pub fn run(mode: &Mode) -> Result<(), Error> {
    let measure = !matches!(mode, Mode::Check);
    if measure && cfg!(debug_assertions) {
        return rerun_in_release(mode);
    }
    let path = match mode {
        Mode::File(path) => path.clone(),
        Mode::Update | Mode::Check => download::pinned(
            &format!("{DATASET_URL}/resolve/{REVISION}/data/formulas.jsonl"),
            &format!("corpus-{REVISION}.jsonl"),
            SHA256,
        )?,
    };
    let pairs = evaluate(&path, measure)?;
    match mode {
        Mode::File(_) => {
            println!("{}", scorecard(&pairs));
            Ok(())
        }
        Mode::Update => {
            let scorecard = scorecard(&pairs);
            let directory = root().join("target/eval");
            std::fs::create_dir_all(&directory)?;
            std::fs::write(directory.join("scorecard.txt"), &scorecard)?;
            println!("{scorecard}");
            let readme = root().join(README);
            let text = std::fs::read_to_string(&readme)?;
            std::fs::write(&readme, replace_table(&text, &table(&pairs))?)?;
            Ok(())
        }
        Mode::Check => {
            let text = std::fs::read_to_string(root().join(README))?;
            if replace_table(&text, &table(&pairs))? == text {
                Ok(())
            } else {
                Err(format!(
                    "the coverage table in {README} differs from the corpus evaluation; \
                     run `cargo xtask eval` and commit the result"
                )
                .into())
            }
        }
    }
}

/// Throughput is measured on a release build, so a debug build of the
/// command runs itself again as one.
fn rerun_in_release(mode: &Mode) -> Result<(), Error> {
    let mut arguments = vec!["--release", "--quiet", "--package", "xtask", "--", "eval"];
    let path;
    if let Mode::File(file) = mode {
        path = file.to_string_lossy().into_owned();
        arguments.extend(["--corpus", &path]);
    }
    crate::run("cargo", &[&["run"], arguments.as_slice()].concat())
}

/// Converts every formula of the corpus file for every supported pair,
/// reading it in chunks so that memory stays bounded.
fn evaluate(path: &Path, measure: bool) -> Result<Vec<Pair>, Error> {
    let mut converters = Vec::new();
    for source in Source::ALL {
        for target in Target::ALL {
            if let Ok(converter) = Converter::new(source, target) {
                converters.push((converter, source.name(), target.name()));
            }
        }
    }
    let mut pairs: Vec<Pair> = converters
        .iter()
        .map(|&(_, source, target)| Pair {
            source,
            target,
            total: Tally::default(),
            by_source: BTreeMap::new(),
            signatures: HashMap::new(),
            elapsed: Duration::ZERO,
        })
        .collect();
    let mut workspace = Workspace::new();
    let mut seen = HashSet::new();
    let mut lines = std::io::BufReader::new(std::fs::File::open(path)?).lines();
    let mut chunk: Vec<Formula> = Vec::with_capacity(CHUNK);
    loop {
        chunk.clear();
        while chunk.len() < CHUNK {
            let Some(line) = lines.next() else { break };
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let formula: Formula = serde_json::from_str(&line)
                .map_err(|e| format!("{}: not a corpus row: {e}", path.display()))?;
            if seen.insert(formula.id.clone()) {
                chunk.push(formula);
            }
        }
        if chunk.is_empty() {
            return Ok(pairs);
        }
        for ((converter, _, _), pair) in converters.iter().zip(&mut pairs) {
            if measure {
                let start = Instant::now();
                for formula in &chunk {
                    let result = converter.convert(&formula.mathml, &mut workspace);
                    std::hint::black_box(result.output.len());
                }
                pair.elapsed += start.elapsed();
            }
            for formula in &chunk {
                let result = converter.convert(&formula.mathml, &mut workspace);
                let mut found: Vec<(&'static str, &str)> = result
                    .fallbacks
                    .iter()
                    .map(|fallback| (fallback.code.name(), fallback.detail))
                    .collect();
                found.sort_unstable();
                found.dedup();
                pair.total.add(&found);
                add_to_group(&mut pair.by_source, &formula.source, &found);
                for (code, detail) in found {
                    let entry = pair
                        .signatures
                        .entry((code, detail.to_owned()))
                        .or_insert_with(|| (0, formula.id.clone()));
                    entry.0 += 1;
                }
            }
        }
    }
}

/// Adds a formula to the tally of the named group, making the tally on
/// first use.
fn add_to_group(groups: &mut BTreeMap<String, Tally>, name: &str, found: &[(&'static str, &str)]) {
    if let Some(tally) = groups.get_mut(name) {
        tally.add(found);
    } else {
        let mut tally = Tally::default();
        tally.add(found);
        groups.insert(name.to_owned(), tally);
    }
}

/// A share as a percentage with one decimal, rounded down so that 100.0%
/// means every formula.
fn percent(part: u64, total: u64) -> String {
    if total == 0 {
        return "-".to_owned();
    }
    let tenths = part * 1000 / total;
    format!("{}.{}%", tenths / 10, tenths % 10)
}

/// The coverage table with the lines that name the corpus.
fn table(pairs: &[Pair]) -> String {
    let mut out = String::new();
    let row = |cells: Vec<String>| format!("| {} |\n", cells.join(" | "));
    out.push_str(&row(COLUMNS.iter().map(|c| c.header.to_owned()).collect()));
    out.push_str(&row(COLUMNS
        .iter()
        .map(|c| if c.right { "---:" } else { "---" }.to_owned())
        .collect()));
    for pair in pairs {
        out.push_str(&row(COLUMNS.iter().map(|c| (c.cell)(pair)).collect()));
    }
    let _ = write!(
        out,
        "\nFormulas are from the [mathconv corpus]({DATASET_URL}/tree/{REVISION}) \
         at revision `{}`. A formula is converted without fallback when the \
         engine converts all of it and reports no fallback code, so no element \
         is kept only as text or left out.\n",
        REVISION.get(..12).unwrap_or(REVISION)
    );
    out
}

/// Replaces the text between the two marker comments of the README.
fn replace_table(readme: &str, table: &str) -> Result<String, Error> {
    let start = readme
        .find(TABLE_START)
        .ok_or_else(|| format!("{README} has no `{TABLE_START}` marker"))?
        + TABLE_START.len();
    let end = readme
        .find(TABLE_END)
        .filter(|&end| end >= start)
        .ok_or_else(|| format!("{README} has no `{TABLE_END}` marker after the start marker"))?;
    Ok(format!(
        "{}\n\n{}\n{}",
        readme.get(..start).unwrap_or_default(),
        table,
        readme.get(end..).unwrap_or_default()
    ))
}

/// The detailed scorecard: per pair and per corpus source, and the most
/// frequent failure signatures.
fn scorecard(pairs: &[Pair]) -> String {
    let mut out = String::new();
    for pair in pairs {
        let _ = writeln!(out, "== {} -> {} ==", pair.source, pair.target);
        let _ = write!(
            out,
            "formulas {}, without fallback {}",
            pair.total.formulas,
            percent(pair.total.clean, pair.total.formulas)
        );
        let seconds = pair.elapsed.as_secs_f64();
        if seconds > 0.0 {
            #[allow(clippy::cast_precision_loss)]
            let rate = pair.total.formulas as f64 / seconds;
            let _ = write!(out, ", throughput {rate:.0} formulas/s on one core");
        }
        out.push_str("\n\nfallback codes (formulas with the code):\n");
        write_codes(&mut out, "  ", &pair.total);
        out.push_str("\nby corpus source:\n");
        for (name, tally) in &pair.by_source {
            let _ = writeln!(
                out,
                "  {name}: {} formulas, without fallback {}",
                tally.formulas,
                percent(tally.clean, tally.formulas)
            );
            write_codes(&mut out, "      ", tally);
        }
        let mut signatures: Vec<_> = pair.signatures.iter().collect();
        signatures.sort_by(|a, b| b.1.0.cmp(&a.1.0).then_with(|| a.0.cmp(b.0)));
        let _ = write!(
            out,
            "\nmost frequent failures (code, detail, formulas, example id):\n"
        );
        for ((code, detail), (count, id)) in signatures.into_iter().take(SIGNATURES_SHOWN) {
            let _ = writeln!(
                out,
                "  {code} `{}`: {count}, e.g. {id}",
                detail.escape_debug()
            );
        }
        out.push('\n');
    }
    out
}

fn write_codes(out: &mut String, indent: &str, tally: &Tally) {
    let mut codes: Vec<_> = tally.codes.iter().collect();
    codes.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    for (code, count) in codes {
        let _ = writeln!(
            out,
            "{indent}{code}: {count} ({})",
            percent(*count, tally.formulas)
        );
    }
}
