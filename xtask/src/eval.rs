//! Corpus evaluation: converts every formula of a corpus for every
//! source-to-target pair the engine supports and reports how well the
//! conversions went.
//!
//! The public corpus is pinned by commit and checksum. The README table
//! evaluates its evaluation sample and is written between two marker
//! comments; `--check` fails when the README differs from a fresh
//! evaluation. `--split` evaluates a whole split of the corpus instead
//! and leaves the README alone.
//!
//! Besides the fallbacks of each conversion, the LaTeX output of every
//! formula goes through the render check, and the output of a formula
//! that carries reference TeX is compared with the reference.

mod cache;
mod html;
mod reference;
mod report;
mod rules;
mod tally;

use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mathconv::{Converter, MathMlOptions, Source, Target, Workspace};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::render::Difference;
use crate::{Error, download, root};
use cache::RenderCache;
use tally::{Comparison, Exclusion, Reference, Tally, Texts, Verdict};

/// Commit of the Hugging Face dataset `viktor-shcherb/mathconv-corpus`
/// that the pinned files come from.
const REVISION: &str = "f84cf205ba12d02f5dc8558dcdf70896e026f66a";

/// A file of the corpus: its path in the dataset and its SHA-256 checksum.
struct Pinned {
    path: &'static str,
    sha256: &'static str,
}

/// The evaluation sample, drawn from the test split.
const EVALUATION: Pinned = Pinned {
    path: "data/evaluation.jsonl",
    sha256: "b9e58ebde61fb76f50bbb7e8e7efd9476bc343cbd7afcb241f9a0ae8ac56910c",
};

const DATASET_URL: &str = "https://huggingface.co/datasets/viktor-shcherb/mathconv-corpus";
const README: &str = "README.md";
const TABLE_START: &str = "<!-- coverage:start -->";
const TABLE_END: &str = "<!-- coverage:end -->";

/// Formulas converted together; the unit of the timing measurement and
/// of a batch for the render check.
const CHUNK: usize = 2048;

/// A split of the corpus.
#[derive(Clone, Copy)]
pub enum Split {
    /// The formulas for developing the converter.
    Dev,
    /// The formulas for reporting results.
    Test,
}

impl Split {
    /// The split called `name`.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "dev" => Some(Self::Dev),
            "test" => Some(Self::Test),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Test => "test",
        }
    }

    /// The compressed file of the split.
    fn file(self) -> Pinned {
        match self {
            Self::Dev => Pinned {
                path: "data/dev.jsonl.gz",
                sha256: "8bc10e1588a955123fee0abe5efb9d20c6202114910b025b2a4ea74246c98937",
            },
            Self::Test => Pinned {
                path: "data/test.jsonl.gz",
                sha256: "9b65f707da66b5329c9b587664d6f028b74d72e746957c71ad5c39c9862ebb56",
            },
        }
    }
}

/// What `cargo xtask eval` is asked to do.
pub enum Mode {
    /// Evaluate the pinned evaluation sample and write the README table.
    Update,
    /// Evaluate the pinned evaluation sample and fail if the README table
    /// differs.
    Check,
    /// Evaluate a whole split of the pinned corpus and print the
    /// scorecard.
    Split(Split),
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
    /// The output without labels, which is compared with the reference.
    compared: String,
    display: bool,
}

/// Runs the evaluation the mode asks for. With `report`, also writes the
/// HTML report of the formulas that look different from their reference;
/// a check never does.
pub fn run(mode: &Mode, report: bool) -> Result<(), Error> {
    let measure = !matches!(mode, Mode::Check);
    if measure && cfg!(debug_assertions) {
        return rerun_in_release(mode, report);
    }
    // The table is a function of the inputs of the evaluation, so a
    // table computed for the same inputs stands for a fresh one.
    let pinned = matches!(mode, Mode::Update | Mode::Check);
    let inputs = if pinned {
        Some(cache::inputs(REVISION)?)
    } else {
        None
    };
    if let (Mode::Check, Some(inputs)) = (mode, &inputs)
        && let Some(table) = cache::recall(inputs)
    {
        return matches_readme(&table);
    }
    let files = match mode {
        Mode::Local(path) => corpus_files(path)?,
        Mode::Update | Mode::Check => vec![download(&EVALUATION)?],
        Mode::Split(split) => vec![download(&split.file())?],
    };
    let pairs = evaluate(&files, measure)?;
    if report {
        println!("report: {}", html::write(&pairs)?.display());
    }
    if let Some(inputs) = &inputs {
        cache::remember(inputs, &report::table(&pairs))?;
    }
    match mode {
        Mode::Local(_) | Mode::Split(_) => write_scorecard(&pairs),
        Mode::Update => {
            write_scorecard(&pairs)?;
            let readme = root().join(README);
            let text = std::fs::read_to_string(&readme)?;
            std::fs::write(&readme, replace_table(&text, &report::table(&pairs))?)?;
            Ok(())
        }
        Mode::Check => matches_readme(&report::table(&pairs)),
    }
}

/// Cached answers that [`verify_cache`] renders again.
const VERIFIED: usize = 1000;

/// Renders a random sample of the cached answers again in a new render
/// check and fails on any difference.
pub fn verify_cache() -> Result<(), Error> {
    let cache = RenderCache::open()?;
    let result = cache.verify(VERIFIED);
    cache.finish()?;
    result
}

/// Fails unless the README holds the table.
fn matches_readme(table: &str) -> Result<(), Error> {
    let text = std::fs::read_to_string(root().join(README))?;
    if replace_table(&text, table)? == text {
        Ok(())
    } else {
        Err(format!(
            "the coverage table in {README} differs from the corpus evaluation; \
             run `cargo xtask eval` and commit the result"
        )
        .into())
    }
}

/// The pinned file of the corpus, downloaded into the build directory
/// unless it is already there.
fn download(file: &Pinned) -> Result<PathBuf, Error> {
    let name = Path::new(file.path)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("a corpus file has no name")?;
    download::pinned(
        &format!("{DATASET_URL}/resolve/{REVISION}/{}", file.path),
        &format!("corpus-{}-{name}", REVISION.get(..12).unwrap_or(REVISION)),
        file.sha256,
    )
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
fn rerun_in_release(mode: &Mode, report: bool) -> Result<(), Error> {
    let mut arguments = vec!["--release", "--quiet", "--package", "xtask", "--", "eval"];
    let path;
    match mode {
        Mode::Local(file) => {
            path = file.to_string_lossy().into_owned();
            arguments.extend(["--corpus", &path]);
        }
        Mode::Split(split) => arguments.extend(["--split", split.name()]),
        Mode::Update | Mode::Check => {}
    }
    if report {
        arguments.push("--report");
    }
    crate::run("cargo", &[&["run"], arguments.as_slice()].concat())
}

/// Converts every formula of the corpus files for every supported pair,
/// reading them in chunks so that memory stays bounded. A source and
/// identifier repeated within a file are skipped.
fn evaluate(files: &[PathBuf], measure: bool) -> Result<Vec<Pair>, Error> {
    let mut converters = Vec::new();
    for &source in Source::ALL {
        for &target in Target::ALL {
            if let (Ok(converter), Ok(unlabelled)) = (
                Converter::new(source, target),
                Converter::new(without_labels(source), target),
            ) {
                converters.push((converter, unlabelled, source.name(), target.name()));
            }
        }
    }
    let mut pairs: Vec<Pair> = converters
        .iter()
        .map(|&(_, _, source, target)| Pair {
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
            for ((converter, unlabelled, _, _), pair) in converters.iter().zip(&mut pairs) {
                if measure {
                    time(*converter, &chunk, &mut workspace, pair);
                }
                let outcomes: Vec<Outcome> = chunk
                    .iter()
                    .map(|formula| outcome(*converter, *unlabelled, formula, &mut workspace))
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

/// The source with the option that leaves labels out. References carry
/// the number of an equation in some documents and not in others, and
/// MathJax draws a tag at the edge of the page, so the comparison with a
/// reference leaves labels out on both sides.
fn without_labels(source: Source) -> Source {
    match source {
        Source::MathMl(options) => Source::MathMl(MathMlOptions {
            drop_labels: true,
            ..options
        }),
    }
}

fn outcome(
    converter: Converter,
    unlabelled: Converter,
    formula: &Formula,
    workspace: &mut Workspace,
) -> Outcome {
    let compared = unlabelled
        .convert(&formula.mathml, workspace)
        .output
        .to_owned();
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
        compared,
        display: result.display,
    }
}

/// Asks the renderers about the LaTeX outputs of the chunk and compares
/// the drawings of the outputs with those of their references.
fn judge(
    chunk: &[Formula],
    outcomes: &[Outcome],
    cache: &mut RenderCache,
) -> Result<Vec<Verdict>, Error> {
    let mut requests = Vec::new();
    let mut rewrites = Vec::with_capacity(chunk.len());
    for (formula, outcome) in chunk.iter().zip(outcomes) {
        requests.push(json!({ "tex": outcome.output, "display": outcome.display }));
        let rewritten = formula
            .tex
            .as_deref()
            .map(|tex| (rules::apply(tex), rules::apply_for_drawing(tex)));
        if let Some((_, drawn)) = &rewritten {
            requests
                .push(json!({ "look": [outcome.compared, drawn.tex], "display": outcome.display }));
        }
        rewrites.push(rewritten);
    }
    let mut answers = cache.ask(&requests)?.into_iter();
    let mut verdicts = Vec::with_capacity(chunk.len());
    for ((formula, outcome), rewritten) in chunk.iter().zip(outcomes).zip(rewrites) {
        let accepted = answers.next().ok_or("missing answer")?;
        let reference = match (&formula.tex, rewritten) {
            (Some(tex), Some((spelled, drawn))) => {
                let looked = answers.next().ok_or("missing answer")?;
                let kind = formula.tex_kind.as_deref().unwrap_or("unspecified");
                Some(Reference {
                    kind: kind.to_owned(),
                    comparison: compare(&looked, outcome, tex, &spelled.tex, &drawn.tex),
                    rules: spelled.changed.iter().map(|rule| rule.name()).collect(),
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

/// How an output compares with its reference. `looked` is the answer of
/// the render check, which compared the drawing of the output without its
/// labels with that of the reference after the rules of
/// [`rules::apply_for_drawing`]. `tex` is the reference as the corpus
/// holds it, `spelled` and `drawn` the reference after the rules for
/// spelling and for drawing.
fn compare(looked: &Value, outcome: &Outcome, tex: &str, spelled: &str, drawn: &str) -> Comparison {
    let drawing = match Difference::read(looked) {
        // The reference is the second string of the comparison.
        Err([_, Some(message)]) => return Comparison::Unrenderable(exclusion(&message, tex)),
        Err(_) => return Comparison::OutputRejected,
        Ok(difference) => difference,
    };
    let (output, reference) = (
        reference::normalise(&outcome.compared),
        reference::normalise(spelled),
    );
    Comparison::Compared {
        drawn: drawing,
        identical: output == reference,
        difference: reference::first_difference(&output, &reference),
        texts: Texts {
            output: outcome.compared.clone(),
            reference: tex.to_owned(),
            rewritten: drawn.to_owned(),
            display: outcome.display,
        },
    }
}

/// Why MathJax rejects a reference, from its message and the reference as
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

/// The README with its coverage table replaced.
fn replace_table(readme: &str, table: &str) -> Result<String, Error> {
    crate::replace_marked(readme, TABLE_START, TABLE_END, &format!("\n\n{table}\n"))
}
