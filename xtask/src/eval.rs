//! Corpus evaluation: converts every formula of a corpus for every
//! source-to-target pair the engine supports and reports how well the
//! conversions went.
//!
//! The public corpus is pinned by commit and checksum. Its coverage table
//! is written into the README between two marker comments, and
//! `--check` fails when the README differs from a fresh evaluation.
//!
//! Besides the fallbacks of each conversion, the LaTeX output of every
//! formula goes through the render check, and the output of a formula
//! that carries reference TeX is compared with the reference.

mod cache;
mod reference;
mod report;
mod rules;
mod tally;

use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mathconv::{Converter, Source, Target, Workspace};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Error, download, root};
use cache::RenderCache;
use tally::{Comparison, Exclusion, Reference, Tally, Verdict};

/// Commit of the Hugging Face dataset `viktor-shcherb/mathconv-corpus`
/// that `data/formulas.jsonl` comes from.
const REVISION: &str = "056e950092ba3379ef8a938e7abe668b61a7d356";
const SHA256: &str = "34649757c638d1e58a916a60d8593671fb7231b3988494698c565b9f1bc624ab";

const DATASET_URL: &str = "https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus";
const README: &str = "README.md";
const TABLE_START: &str = "<!-- coverage:start -->";
const TABLE_END: &str = "<!-- coverage:end -->";

/// Formulas converted together; the unit of the timing measurement and
/// of a batch for the render check.
const CHUNK: usize = 2048;

/// What `cargo xtask eval` is asked to do.
pub enum Mode {
    /// Evaluate the pinned corpus and write the README table.
    Update,
    /// Evaluate the pinned corpus and fail if the README table differs.
    Check,
    /// Evaluate a local corpus file, or the files of a directory, and
    /// print the scorecard.
    Local(PathBuf),
}

/// One row of a corpus file; other fields are ignored.
#[derive(Deserialize)]
struct Formula {
    id: String,
    mathml: String,
    source: String,
    producer: Option<String>,
    /// Reference TeX and what kind it is: `author` or `normalised`.
    tex: Option<String>,
    tex_kind: Option<String>,
}

/// The results of one source-to-target pair.
pub struct Pair {
    source: &'static str,
    target: &'static str,
    /// Whether the target is LaTeX, so that the renderers apply.
    renders: bool,
    total: Tally,
    by_source: BTreeMap<String, Tally>,
    by_producer: BTreeMap<String, Tally>,
}

impl Pair {
    /// Applies `change` to the tallies of the whole corpus, of the
    /// formula's source and of its producer.
    fn each(&mut self, formula: &Formula, mut change: impl FnMut(&mut Tally)) {
        change(&mut self.total);
        change(self.by_source.entry(formula.source.clone()).or_default());
        if let Some(producer) = &formula.producer {
            change(self.by_producer.entry(producer.clone()).or_default());
        }
    }
}

/// The conversion of one formula.
struct Outcome {
    /// Distinct fallback codes with their details.
    codes: Vec<(&'static str, String)>,
    output: String,
    display: bool,
}

/// Runs the evaluation the mode asks for.
pub fn run(mode: &Mode) -> Result<(), Error> {
    let measure = !matches!(mode, Mode::Check);
    if measure && cfg!(debug_assertions) {
        return rerun_in_release(mode);
    }
    let files = match mode {
        Mode::Local(path) => corpus_files(path)?,
        Mode::Update | Mode::Check => vec![download::pinned(
            &format!("{DATASET_URL}/resolve/{REVISION}/data/formulas.jsonl"),
            &format!("corpus-{REVISION}.jsonl"),
            SHA256,
        )?],
    };
    let pairs = evaluate(&files, measure)?;
    match mode {
        Mode::Local(_) => write_scorecard(&pairs),
        Mode::Update => {
            write_scorecard(&pairs)?;
            let readme = root().join(README);
            let text = std::fs::read_to_string(&readme)?;
            std::fs::write(&readme, replace_table(&text, &report::table(&pairs))?)?;
            Ok(())
        }
        Mode::Check => {
            let text = std::fs::read_to_string(root().join(README))?;
            if replace_table(&text, &report::table(&pairs))? == text {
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

/// Opens a corpus file for reading lines; a name ending in `.gz` is
/// decompressed.
fn open(path: &Path) -> Result<Box<dyn BufRead>, Error> {
    let file = std::fs::File::open(path)?;
    if path.extension().is_some_and(|e| e == "gz") {
        Ok(Box::new(BufReader::new(flate2::read::GzDecoder::new(file))))
    } else {
        Ok(Box::new(BufReader::new(file)))
    }
}

/// Prints the scorecard and writes it to `target/eval/scorecard.txt`.
fn write_scorecard(pairs: &[Pair]) -> Result<(), Error> {
    let scorecard = report::scorecard(pairs);
    let directory = root().join("target/eval");
    std::fs::create_dir_all(&directory)?;
    std::fs::write(directory.join("scorecard.txt"), &scorecard)?;
    println!("{scorecard}");
    Ok(())
}

/// The corpus file itself, or the row files of a directory: its JSON
/// Lines files, compressed or not, except the `.documents.jsonl` files
/// and hidden ones.
fn corpus_files(path: &Path) -> Result<Vec<PathBuf>, Error> {
    if !path.is_dir() {
        return Ok(vec![path.to_path_buf()]);
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let file = entry?.path();
        if file.is_file() && is_row_file(&file) {
            files.push(file);
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(format!("{} holds no row files", path.display()).into());
    }
    Ok(files)
}

/// Whether a file is a row file: its name ends in `.jsonl` or `.jsonl.gz`
/// and it is neither a `.documents` file nor hidden.
fn is_row_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            let rows = name
                .strip_suffix(".jsonl")
                .or_else(|| name.strip_suffix(".jsonl.gz"));
            rows.is_some_and(|stem| !stem.ends_with(".documents")) && !name.starts_with('.')
        })
}

/// Throughput is measured on a release build, so a debug build of the
/// command runs itself again as one.
fn rerun_in_release(mode: &Mode) -> Result<(), Error> {
    let mut arguments = vec!["--release", "--quiet", "--package", "xtask", "--", "eval"];
    let path;
    if let Mode::Local(file) = mode {
        path = file.to_string_lossy().into_owned();
        arguments.extend(["--corpus", &path]);
    }
    crate::run("cargo", &[&["run"], arguments.as_slice()].concat())
}

/// Converts every formula of the corpus files for every supported pair,
/// reading them in chunks so that memory stays bounded. A source and
/// identifier repeated within a file are skipped.
fn evaluate(files: &[PathBuf], measure: bool) -> Result<Vec<Pair>, Error> {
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
            renders: target == "latex",
            total: Tally::default(),
            by_source: BTreeMap::new(),
            by_producer: BTreeMap::new(),
        })
        .collect();
    let mut cache = RenderCache::open()?;
    let mut workspace = Workspace::new();
    for path in files {
        let mut seen = HashSet::new();
        let mut lines = open(path)?.lines();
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
                if seen.insert((formula.source.clone(), formula.id.clone())) {
                    chunk.push(formula);
                }
            }
            if chunk.is_empty() {
                break;
            }
            for ((converter, _, _), pair) in converters.iter().zip(&mut pairs) {
                if measure {
                    time(*converter, &chunk, &mut workspace, pair);
                }
                let outcomes: Vec<Outcome> = chunk
                    .iter()
                    .map(|formula| outcome(*converter, formula, &mut workspace))
                    .collect();
                let verdicts = if pair.renders {
                    judge(&chunk, &outcomes, &mut cache)?
                } else {
                    Vec::new()
                };
                for (index, (formula, outcome)) in chunk.iter().zip(&outcomes).enumerate() {
                    let verdict = verdicts.get(index);
                    pair.each(formula, |tally| {
                        tally.add(&formula.id, &outcome.codes, verdict);
                    });
                }
            }
        }
        if files.len() > 1 {
            eprintln!("eval: {}", path.display());
        }
    }
    cache.finish()?;
    Ok(pairs)
}

/// Converts the chunk once more and adds the time to the tallies.
fn time(converter: Converter, chunk: &[Formula], workspace: &mut Workspace, pair: &mut Pair) {
    for formula in chunk {
        let start = Instant::now();
        let result = converter.convert(&formula.mathml, workspace);
        std::hint::black_box(result.output.len());
        let elapsed: Duration = start.elapsed();
        pair.each(formula, |tally| tally.elapsed += elapsed);
    }
}

fn outcome(converter: Converter, formula: &Formula, workspace: &mut Workspace) -> Outcome {
    let result = converter.convert(&formula.mathml, workspace);
    let mut codes: Vec<(&'static str, String)> = result
        .fallbacks
        .iter()
        .map(|fallback| (fallback.code.name(), fallback.detail.to_owned()))
        .collect();
    codes.sort_unstable();
    codes.dedup();
    Outcome {
        codes,
        output: result.output.to_owned(),
        display: result.display,
    }
}

/// Asks the renderers about the LaTeX outputs of the chunk and compares
/// the outputs with their references.
fn judge(
    chunk: &[Formula],
    outcomes: &[Outcome],
    cache: &mut RenderCache,
) -> Result<Vec<Verdict>, Error> {
    let mut requests = Vec::new();
    let mut rewrites = Vec::with_capacity(chunk.len());
    for (formula, outcome) in chunk.iter().zip(outcomes) {
        requests.push(json!({ "tex": outcome.output, "display": outcome.display }));
        let rewritten = formula.tex.as_deref().map(rules::apply);
        if let Some(rewritten) = &rewritten {
            requests.push(
                json!({ "compare": [outcome.output, rewritten.tex], "display": outcome.display }),
            );
        }
        rewrites.push(rewritten);
    }
    let mut answers = cache.ask(&requests)?.into_iter();
    let mut verdicts = Vec::with_capacity(chunk.len());
    for ((formula, outcome), rewritten) in chunk.iter().zip(outcomes).zip(rewrites) {
        let accepted = answers.next().ok_or("missing answer")?;
        let reference = match (&formula.tex, rewritten) {
            (Some(tex), Some(rewritten)) => {
                let compared = answers.next().ok_or("missing answer")?;
                let kind = formula.tex_kind.as_deref().unwrap_or("unspecified");
                Some(Reference {
                    kind: kind.to_owned(),
                    comparison: compare(&compared, &outcome.output, tex, &rewritten.tex),
                    rules: rewritten.changed.iter().map(|rule| rule.name()).collect(),
                })
            }
            _ => None,
        };
        verdicts.push(Verdict {
            katex: rejection(&accepted["katex"]),
            mathjax: rejection(&accepted["mathjax"]),
            reference,
        });
    }
    Ok(verdicts)
}

/// The message of a renderer that rejects the output, without the
/// position and the quoted input that make messages differ.
fn rejection(answer: &Value) -> Option<String> {
    let message = answer.as_str()?;
    Some(
        message
            .split(" at position ")
            .next()
            .unwrap_or(message)
            .to_owned(),
    )
}

/// How an output compares with its reference, from the answer of the
/// render check, which compared it with the reference after the rules
/// of [`rules`]. `tex` is the reference as the corpus holds it and
/// `rewritten` the reference after the rules.
fn compare(answer: &Value, output: &str, tex: &str, rewritten: &str) -> Comparison {
    // The reference is the second string of the comparison.
    if let Some(message) = answer["errors"][1].as_str() {
        return Comparison::Unrenderable(exclusion(message, tex));
    }
    let (output, reference) = (
        reference::normalise(output),
        reference::normalise(rewritten),
    );
    Comparison::Compared {
        same: answer["same"] == true,
        identical: output == reference,
        difference: reference::first_difference(&output, &reference),
    }
}

/// Why KaTeX rejects a reference, from its message and the reference as
/// the corpus holds it.
fn exclusion(message: &str, tex: &str) -> Exclusion {
    if tex.chars().any(|c| ('\u{e000}'..='\u{f8ff}').contains(&c)) {
        Exclusion::PrivateUse
    } else if message.contains("Undefined control sequence") {
        Exclusion::UndefinedMacro
    } else {
        Exclusion::Other
    }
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
