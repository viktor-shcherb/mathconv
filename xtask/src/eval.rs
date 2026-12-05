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
//! A corpus row holds a formula in one source format: MathML, in the
//! `mathml` field, or any format named by its `format` field with the
//! formula in `formula`. Each formula is converted by every pair whose
//! source is its format. Besides the fallbacks of each conversion, the
//! LaTeX output of every formula goes through the render check, is read
//! again as LaTeX to check that it stays the same, and is compared with
//! the reference: the TeX that a MathML formula carries, or the LaTeX
//! input itself.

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

use mathconv::{
    Converter, LatexSourceOptions, MathMlOptions, OptionValue, Source, Target, Workspace,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::render::Difference;
use crate::{Error, download, root};
use cache::RenderCache;
use tally::{Comparison, Exclusion, Reference, Reread, Tally, Texts, Verdict};

/// Commit of the Hugging Face dataset `viktor-shcherb/mathconv-corpus`
/// that the pinned files come from.
const REVISION: &str = "f84cf205ba12d02f5dc8558dcdf70896e026f66a";

/// A file of the corpus: its path in the dataset and its SHA-256 checksum.
struct Pinned {
    path: &'static str,
    sha256: &'static str,
}

/// The files of the evaluation sample, drawn from the test split: its
/// rows, and the macro definitions of their documents in a file whose
/// name ends in `.contexts.jsonl`.
const EVALUATION: &[Pinned] = &[Pinned {
    path: "data/evaluation.jsonl",
    sha256: "b9e58ebde61fb76f50bbb7e8e7efd9476bc343cbd7afcb241f9a0ae8ac56910c",
}];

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

/// One row of a corpus file, in either layout; other fields are
/// ignored.
#[derive(Deserialize)]
struct RawRow {
    id: String,
    source: String,
    producer: Option<String>,
    /// A MathML formula, in the layout of the published MathML corpus.
    mathml: Option<String>,
    /// Reference TeX and what kind it is: `author` or `normalised`.
    tex: Option<String>,
    tex_kind: Option<String>,
    /// The format and the formula, in the layout that names the format.
    format: Option<String>,
    formula: Option<String>,
    /// The delimiter that enclosed the formula in its document, such as
    /// `$$` or an environment name.
    delimiter: Option<String>,
    /// `display` or `inline`.
    context: Option<String>,
    /// `author` for a formula a person wrote.
    written_by: Option<String>,
    /// The record of the macro definitions of the formula's document.
    document_context: Option<String>,
}

/// One formula to evaluate.
struct Formula {
    id: String,
    source: String,
    producer: Option<String>,
    /// The source format.
    format: String,
    /// The input, as the converter receives it.
    input: String,
    /// Reference TeX and what kind it is; for a LaTeX input, the input.
    tex: Option<String>,
    tex_kind: Option<String>,
    /// The preamble of the formula's document, for a LaTeX input.
    preamble: Option<std::rc::Rc<str>>,
}

impl Formula {
    /// The formula of a row, with the preamble of its document from
    /// `contexts`; none for a row of neither layout.
    fn of(row: RawRow, contexts: &Contexts) -> Option<Self> {
        if let Some(mathml) = row.mathml {
            return Some(Self {
                id: row.id,
                source: row.source,
                producer: row.producer,
                format: "mathml".to_owned(),
                input: mathml,
                tex: row.tex,
                tex_kind: row.tex_kind,
                preamble: None,
            });
        }
        let format = row.format?;
        let formula = row.formula?;
        let latex = format == "latex";
        let preamble = row
            .document_context
            .as_ref()
            .and_then(|id| contexts.get(id))
            .cloned();
        let (input, body) = if latex {
            delimit(&formula, row.delimiter.as_deref(), row.context.as_deref())
        } else {
            (formula.clone(), formula)
        };
        let tex = latex.then(|| match &preamble {
            Some(preamble) => format!("{preamble}\n{body}"),
            None => body,
        });
        let kind = row.written_by.as_deref().map(|written_by| {
            if written_by == "author" {
                "author"
            } else {
                "normalised"
            }
        });
        Some(Self {
            id: row.id,
            source: row.source,
            producer: row.producer,
            format,
            input,
            tex,
            tex_kind: latex.then(|| kind.unwrap_or("author").to_owned()),
            preamble,
        })
    }
}

/// The LaTeX input of a formula from its document, with the delimiters
/// it had there, and the formula as a renderer takes it: the body, with
/// an environment that is the delimiter kept around it.
fn delimit(formula: &str, delimiter: Option<&str>, context: Option<&str>) -> (String, String) {
    let display = context == Some("display");
    let (open, close) = match delimiter {
        Some("$" | "m" | "\\(") => ("$", "$"),
        Some("$$" | "\\[" | "md" | "me" | "md/mrow") => ("$$", "$$"),
        Some(name)
            if name.chars().all(|c| c.is_ascii_alphabetic() || c == '*') && name.len() > 1 =>
        {
            let input = format!("\\begin{{{name}}}{formula}\\end{{{name}}}");
            return (input.clone(), input);
        }
        _ if display => ("$$", "$$"),
        _ => ("$", "$"),
    };
    (format!("{open}{formula}{close}"), formula.to_owned())
}

/// The preambles of the documents of a corpus, by the identifier of the
/// record that holds their definitions.
type Contexts = std::collections::HashMap<String, std::rc::Rc<str>>;

/// One record of macro definitions of a document.
#[derive(Deserialize)]
struct Context {
    id: String,
    #[serde(default)]
    definitions: Vec<Definition>,
}

/// One definition of a context record.
#[derive(Deserialize)]
struct Definition {
    command: String,
    name: String,
    #[serde(default)]
    args: u8,
    default: Option<String>,
    body: Option<String>,
}

impl Definition {
    /// The definition as LaTeX, as a preamble holds it; none for a kind
    /// of definition that a formula cannot use.
    fn latex(&self) -> Option<String> {
        let name = &self.name;
        let body = self.body.as_deref().unwrap_or("");
        let args = self.args;
        Some(match self.command.trim_end_matches('*') {
            "newcommand" | "renewcommand" | "providecommand" | "DeclareRobustCommand" => {
                let arguments = match (args, &self.default) {
                    (0, _) => String::new(),
                    (_, Some(default)) => format!("[{args}][{default}]"),
                    (_, None) => format!("[{args}]"),
                };
                format!("\\{}{{{name}}}{arguments}{{{body}}}", self.command)
            }
            "def" | "gdef" | "edef" | "xdef" => {
                let params: String = (1..=args)
                    .flat_map(|n| ['#', char::from(b'0' + n % 10)])
                    .collect();
                format!("\\{}{name}{params}{{{body}}}", self.command)
            }
            "let" => format!("\\let{name}{body}"),
            "DeclareMathOperator" => format!("\\{}{{{name}}}{{{body}}}", self.command),
            _ => return None,
        })
    }
}

/// Reads the context records of the `.contexts.jsonl` files of a corpus.
fn read_contexts(files: &[PathBuf]) -> Result<Contexts, Error> {
    let mut contexts = Contexts::new();
    for path in files {
        for line in open(path)?.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let context: Context = serde_json::from_str(&line)
                .map_err(|e| format!("{}: not a context record: {e}", path.display()))?;
            let preamble: Vec<String> = context
                .definitions
                .iter()
                .filter_map(Definition::latex)
                .collect();
            contexts.insert(context.id, preamble.join("\n").into());
        }
    }
    Ok(contexts)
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
    /// For a LaTeX output, what reading it again as LaTeX gives.
    reread: Reread<String>,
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
    let (files, contexts) = match mode {
        Mode::Local(path) => (corpus_files(path)?, read_contexts(&context_files(path)?)?),
        Mode::Update | Mode::Check => {
            let mut rows = Vec::new();
            let mut contexts = Vec::new();
            for file in EVALUATION {
                let path = download(file)?;
                if file.path.ends_with(".contexts.jsonl") {
                    contexts.push(path);
                } else {
                    rows.push(path);
                }
            }
            (rows, read_contexts(&contexts)?)
        }
        Mode::Split(split) => (vec![download(&split.file())?], Contexts::new()),
    };
    let pairs = evaluate(&files, &contexts, measure)?;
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
            rows.is_some_and(|stem| !stem.ends_with(".documents") && !stem.ends_with(".contexts"))
                && !name.starts_with('.')
        })
}

/// The context files of a corpus directory: its `.contexts.jsonl` files,
/// which hold the macro definitions of documents.
fn context_files(path: &Path) -> Result<Vec<PathBuf>, Error> {
    if !path.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let file = entry?.path();
        if file
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".contexts.jsonl") && !name.starts_with('.'))
        {
            files.push(file);
        }
    }
    files.sort();
    Ok(files)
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

/// The converters of one pair: with the default options, and with the
/// labels of lines left out, for the comparison with the reference.
struct Converters {
    converter: Converter,
    unlabelled: Converter,
}

impl Converters {
    /// The converters of a pair, with `preamble` for a LaTeX source.
    fn of(source: &Source, target: Target, preamble: Option<&str>) -> Option<Self> {
        let with = |source: Source| {
            let source = match (source, preamble) {
                (Source::Latex(options), Some(preamble)) => {
                    let mut options = options;
                    mathconv::FormatOptions::set(
                        &mut options,
                        "preamble",
                        OptionValue::Text(preamble),
                    );
                    Source::Latex(options)
                }
                (source, _) => source,
            };
            Converter::new(source, target).ok()
        };
        Some(Self {
            converter: with(source.clone())?,
            unlabelled: with(without_labels(source.clone()))?,
        })
    }
}

/// The converters of every supported pair, with the empty tally of each.
fn pairs() -> (Vec<(Source, Target, Converters)>, Vec<Pair>) {
    let mut converters = Vec::new();
    let mut pairs = Vec::new();
    for source in Source::ALL {
        for &target in Target::ALL {
            if let Some(pair) = Converters::of(source, target, None) {
                converters.push((source.clone(), target, pair));
                pairs.push(Pair {
                    source: source.name(),
                    target: target.name(),
                    renders: target.name() == "latex",
                    total: Tally::default(),
                    by_source: BTreeMap::new(),
                    by_producer: BTreeMap::new(),
                });
            }
        }
    }
    (converters, pairs)
}

/// Converts every formula of the corpus files for every supported pair
/// whose source is its format, reading them in chunks so that memory stays
/// bounded. A source and identifier repeated within a file are skipped.
fn evaluate(files: &[PathBuf], contexts: &Contexts, measure: bool) -> Result<Vec<Pair>, Error> {
    let (converters, mut pairs) = pairs();
    // Converters with the preamble of a document, made when first needed.
    let mut with_preamble: std::collections::HashMap<(usize, *const u8), Converters> =
        std::collections::HashMap::new();
    let reader = Converter::from_names("latex", "latex", []).ok();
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
                let row: RawRow = serde_json::from_str(&line)
                    .map_err(|e| format!("{}: not a corpus row: {e}", path.display()))?;
                let Some(formula) = Formula::of(row, contexts) else {
                    continue;
                };
                if seen.insert((formula.source.clone(), formula.id.clone())) {
                    chunk.push(formula);
                }
            }
            if chunk.is_empty() {
                break;
            }
            for (index, ((source, target, base), pair)) in
                converters.iter().zip(&mut pairs).enumerate()
            {
                let formulas: Vec<&Formula> = chunk
                    .iter()
                    .filter(|formula| formula.format == source.name())
                    .collect();
                if formulas.is_empty() {
                    continue;
                }
                let mut pick = |formula: &Formula| -> Converters {
                    let Some(preamble) = &formula.preamble else {
                        return Converters {
                            converter: base.converter.clone(),
                            unlabelled: base.unlabelled.clone(),
                        };
                    };
                    let key = (index, preamble.as_ptr());
                    let converters = with_preamble.entry(key).or_insert_with(|| {
                        Converters::of(source, *target, Some(preamble)).unwrap_or(Converters {
                            converter: base.converter.clone(),
                            unlabelled: base.unlabelled.clone(),
                        })
                    });
                    Converters {
                        converter: converters.converter.clone(),
                        unlabelled: converters.unlabelled.clone(),
                    }
                };
                let chosen: Vec<Converters> =
                    formulas.iter().map(|formula| pick(formula)).collect();
                if measure {
                    time(&formulas, &chosen, &mut workspace, pair);
                }
                let outcomes: Vec<Outcome> = formulas
                    .iter()
                    .zip(&chosen)
                    .map(|(formula, converters)| {
                        outcome(
                            converters,
                            reader.as_ref().filter(|_| pair.renders),
                            formula,
                            &mut workspace,
                        )
                    })
                    .collect();
                let verdicts = if pair.renders {
                    judge(&formulas, &outcomes, &mut cache)?
                } else {
                    Vec::new()
                };
                for (index, (formula, outcome)) in formulas.iter().zip(&outcomes).enumerate() {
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

/// Converts the formulas once more and adds the time to the tallies.
fn time(
    formulas: &[&Formula],
    converters: &[Converters],
    workspace: &mut Workspace,
    pair: &mut Pair,
) {
    for (formula, converters) in formulas.iter().zip(converters) {
        let start = Instant::now();
        let result = converters.converter.convert(&formula.input, workspace);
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
        Source::Latex(options) => Source::Latex(LatexSourceOptions {
            drop_labels: true,
            ..options
        }),
    }
}

/// Converts a formula. With `reader`, the LaTeX output is converted again
/// as LaTeX, which must give it back unchanged.
fn outcome(
    converters: &Converters,
    reader: Option<&Converter>,
    formula: &Formula,
    workspace: &mut Workspace,
) -> Outcome {
    let compared = converters
        .unlabelled
        .convert(&formula.input, workspace)
        .output
        .to_owned();
    let result = converters.converter.convert(&formula.input, workspace);
    let mut codes: Vec<(&'static str, String)> = result
        .fallbacks
        .iter()
        .map(|fallback| (fallback.code.name(), fallback.detail.to_owned()))
        .collect();
    codes.sort_unstable();
    codes.dedup();
    let output = result.output.to_owned();
    let display = result.display;
    // The output is read again in the mode it was written for.
    let reread = reader.map(|reader| {
        let input = if display {
            format!("\\[{output}\\]")
        } else {
            output.clone()
        };
        let again = reader.convert(&input, workspace).output.to_owned();
        if again == output {
            Reread::Stable
        } else {
            Reread::Changed(again)
        }
    });
    let reread = reread.unwrap_or(Reread::NotRead);
    Outcome {
        codes,
        output,
        compared,
        display,
        reread,
    }
}

/// Asks the renderers about the LaTeX outputs of the formulas and their
/// LaTeX inputs, and compares the drawings of the outputs with those of
/// their references.
fn judge(
    formulas: &[&Formula],
    outcomes: &[Outcome],
    cache: &mut RenderCache,
) -> Result<Vec<Verdict>, Error> {
    let mut requests = Vec::new();
    let mut rewrites = Vec::with_capacity(formulas.len());
    for (formula, outcome) in formulas.iter().zip(outcomes) {
        requests.push(json!({ "tex": outcome.output, "display": outcome.display }));
        let latex = formula.format == "latex";
        if latex && let Some(tex) = &formula.tex {
            requests.push(json!({ "tex": tex, "display": outcome.display }));
        }
        let rewritten = formula.tex.as_deref().map(|tex| {
            if latex {
                // A LaTeX input is compared as it stands, but for its
                // tags, which the output compared leaves out too.
                (
                    rules::apply_only(tex, &[rules::Rule::Tags]),
                    rules::apply_only(tex, &[rules::Rule::Tags]),
                )
            } else {
                (rules::apply(tex), rules::apply_for_drawing(tex))
            }
        });
        if let Some((_, drawn)) = &rewritten {
            requests
                .push(json!({ "look": [outcome.compared, drawn.tex], "display": outcome.display }));
        }
        rewrites.push(rewritten);
    }
    let mut answers = cache.ask(&requests)?.into_iter();
    let mut verdicts = Vec::with_capacity(formulas.len());
    for ((formula, outcome), rewritten) in formulas.iter().zip(outcomes).zip(rewrites) {
        let accepted = answers.next().ok_or("missing answer")?;
        let input = if formula.format == "latex" && formula.tex.is_some() {
            let answer = answers.next().ok_or("missing answer")?;
            Some((answer["katex"].is_null(), answer["mathjax"].is_null()))
        } else {
            None
        };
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
            input,
            reread: match &outcome.reread {
                Reread::NotRead => Reread::NotRead,
                Reread::Stable => Reread::Stable,
                Reread::Changed(again) => Reread::Changed(reference::first_difference(
                    &reference::normalise(&outcome.output),
                    &reference::normalise(again),
                )),
            },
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
