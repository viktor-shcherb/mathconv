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
mod contexts;
mod html;
mod reference;
mod report;
mod rules;
mod tally;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mathconv::{
    Converter, LatexSourceOptions, MathMlSourceOptions, OptionValue, Source, Target, Workspace,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::render::Difference;
use crate::{Error, download, root};
use cache::RenderCache;
use contexts::{Contexts, read_contexts};
use tally::{Comparison, Exclusion, Reference, Tally, Texts, Verdict};

/// Commit of the Hugging Face dataset `viktor-shcherb/mathconv-corpus`
/// that the pinned files come from.
const REVISION: &str = "0db52f3f1183fa7e396dc5bcbe659235ae48e71c";

/// A file of the corpus: its path in the dataset and its SHA-256 checksum.
struct Pinned {
    path: &'static str,
    sha256: &'static str,
}

/// The files of the evaluation sample, drawn from the test split: the
/// rows of each format; the twins of its rows, which only give the
/// reference TeX of a MathML row; and the macro definitions of the
/// documents of LaTeX rows, in a file whose name ends in
/// `.contexts.jsonl`.
const EVALUATION: &[Pinned] = &[
    Pinned {
        path: "jsonl/latex/evaluation.jsonl",
        sha256: "15b915d60275cd32d26c11a4a0e26bf670e3ae616a51084a8368b2d68a691fc5",
    },
    Pinned {
        path: "jsonl/mathml/evaluation.jsonl",
        sha256: "b9013676866cf2f343adae23ff29fb47429c715df7ad8450fc60ee8cb1e9f6e5",
    },
    Pinned {
        path: "jsonl/typst/evaluation.jsonl",
        sha256: "d533e0857afe7ad8ad0e6058384a8ea8c6fb6fca4e532427fc8b0e3011d8e393",
    },
    Pinned {
        path: "jsonl/omml/evaluation.jsonl",
        sha256: "5c9550a992335b4be0394bc837439fd3387be1c7f75d4c386ddb5792ba6e1067",
    },
    Pinned {
        path: "jsonl/unicodemath/evaluation.jsonl",
        sha256: "7b0e7bf76f79081e4e027a697d4a83bb15dcc4a01c7d3115c077820716813238",
    },
    Pinned {
        path: "jsonl/asciimath/evaluation.jsonl",
        sha256: "d218b9f3d9a9800155da0e365b4f1a999cb83caee931f6ac101957e7dbc0b292",
    },
    Pinned {
        path: TWINS,
        sha256: "e03fcf63c463cde4c60a5bc967afd75e8cd91302a66e7676ce369b4993f91c1e",
    },
    Pinned {
        path: "jsonl/contexts/latex.contexts.jsonl",
        sha256: "cf785cf5cadaaaba583ade596edc2e23822fd93e0b34f612ccef050d68cca1c6",
    },
];

/// The file of the twins of the evaluation sample.
const TWINS: &str = "jsonl/evaluation-twins/evaluation.jsonl";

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

    /// The compressed files of the split, one for each format that a
    /// reader of the engine reads.
    fn files(self) -> [Pinned; 2] {
        match self {
            Self::Dev => [
                Pinned {
                    path: "jsonl/latex/dev.jsonl.gz",
                    sha256: "2eb639de46d2ded602d11b18cd000d851837d629f0108aeb9f7179cd4c4f04ec",
                },
                Pinned {
                    path: "jsonl/mathml/dev.jsonl.gz",
                    sha256: "76a323aa65ead0e024a3cb005eec13f28d09ec37c6b0ac94e94529c8469837ab",
                },
            ],
            Self::Test => [
                Pinned {
                    path: "jsonl/latex/test.jsonl.gz",
                    sha256: "44d21305de4712aa54f0206f145e0929b99eca0852b6f1008c6c5807c1957505",
                },
                Pinned {
                    path: "jsonl/mathml/test.jsonl.gz",
                    sha256: "b62986cba0ab550e95852cfee6420b786e8d1134b0224124cd2e45e16d0a3219",
                },
            ],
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
struct RawRow {
    id: String,
    source: String,
    producer: Option<String>,
    format: String,
    formula: String,
    /// The delimiter that enclosed the formula in its document, such as
    /// `$$` or an environment name.
    delimiter: Option<String>,
    /// `display` or `inline`.
    context: Option<String>,
    /// `author` for a formula a person wrote.
    written_by: Option<String>,
    /// The record of the macro definitions of the formula's document.
    document_context: Option<String>,
    /// Whether the formula uses a definition of its document.
    uses_context: Option<bool>,
    /// The rows of the same formula in other formats, if any.
    #[serde(default)]
    twins: Option<Vec<Twin>>,
}

/// A row of the same formula in another format.
#[derive(Deserialize)]
struct Twin {
    format: String,
    id: String,
    /// How the twin relates to the row, such as `source-of` for the TeX
    /// that a MathML row was made from.
    relation: String,
}

impl Twin {
    /// Whether the twin is TeX that gives the reference of a MathML row:
    /// the TeX it was made from, or the same formula written in TeX.
    fn is_reference(&self) -> bool {
        self.format == "latex" && matches!(self.relation.as_str(), "source-of" | "alternative")
    }
}

/// The reference TeX of MathML rows, by the source and identifier of the
/// LaTeX row that holds it: the formula, and whether a person wrote it.
type References = HashMap<(String, String), (String, bool)>;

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
    /// Whether the formula uses a definition of its document.
    uses_context: bool,
}

impl Formula {
    /// The formula of a row, with the preamble of its document from
    /// `contexts` and, for a MathML row, its reference TeX from
    /// `references`.
    fn of(row: RawRow, contexts: &Contexts, references: &References) -> Self {
        let RawRow {
            format, formula, ..
        } = row;
        if format == "mathml" {
            let reference = row
                .twins
                .iter()
                .flatten()
                .filter(|twin| twin.is_reference())
                .find_map(|twin| references.get(&(row.source.clone(), twin.id.clone())));
            return Self {
                id: row.id,
                source: row.source,
                producer: row.producer,
                format,
                input: formula,
                tex: reference.map(|(tex, _)| tex.clone()),
                tex_kind: reference
                    .map(|&(_, author)| if author { "author" } else { "normalised" }.to_owned()),
                preamble: None,
                uses_context: false,
            };
        }
        let latex = format == "latex";
        let document = row
            .document_context
            .as_ref()
            .and_then(|id| contexts.get(id));
        let preamble = document.map(|document| document.preamble.clone());
        let (input, body) = if latex {
            delimit(&formula, row.delimiter.as_deref(), row.context.as_deref())
        } else {
            (formula.clone(), formula)
        };
        let tex = latex.then(|| match document {
            Some(document) => format!("{}{body}", document.for_renderers(&body)),
            None => body,
        });
        let kind = row.written_by.as_deref().map(|written_by| {
            if written_by == "author" {
                "author"
            } else {
                "normalised"
            }
        });
        Self {
            id: row.id,
            source: row.source,
            producer: row.producer,
            format,
            input,
            tex,
            tex_kind: latex.then(|| kind.unwrap_or("author").to_owned()),
            uses_context: row.uses_context.unwrap_or(preamble.is_some()),
            preamble,
        }
    }

    /// The formula as text input: the text that `to_text` converts it to,
    /// with the reference TeX of the formula.
    fn as_text(&self, to_text: &Converters, workspace: &mut Workspace) -> Self {
        Self {
            id: self.id.clone(),
            source: self.source.clone(),
            producer: self.producer.clone(),
            format: "text".to_owned(),
            input: to_text
                .converter
                .convert(&self.input, workspace)
                .output
                .to_owned(),
            tex: self.tex.clone(),
            tex_kind: self.tex_kind.clone(),
            preamble: None,
            uses_context: false,
        }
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
    /// The result of each check of the output: none when it holds, the
    /// first difference when it does not.
    checks: Vec<(&'static str, Option<(String, String)>)>,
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
    let (files, twins, contexts) = match mode {
        Mode::Local(path) => (
            corpus_files(path)?,
            files_ending(path, ".twins.jsonl")?,
            read_contexts(&files_ending(path, ".contexts.jsonl")?)?,
        ),
        Mode::Update | Mode::Check => {
            let mut rows = Vec::new();
            let mut twins = Vec::new();
            let mut contexts = Vec::new();
            for file in EVALUATION {
                let path = download(file)?;
                if file.path.ends_with(".contexts.jsonl") {
                    contexts.push(path);
                } else if file.path == TWINS {
                    twins.push(path);
                } else {
                    rows.push(path);
                }
            }
            (rows, twins, read_contexts(&contexts)?)
        }
        Mode::Split(split) => {
            let rows = split
                .files()
                .iter()
                .map(download)
                .collect::<Result<_, _>>()?;
            (rows, Vec::new(), Contexts::new())
        }
    };
    let references = read_references(&files, &twins)?;
    let pairs = evaluate(&files, &contexts, &references, measure)?;
    if report {
        println!("report: {}", html::write(&pairs)?.display());
    }
    let throughput = crate::throughput::committed()?;
    let table = report::table(&pairs, Some(&throughput));
    if let Some(inputs) = &inputs {
        cache::remember(inputs, &table)?;
    }
    match mode {
        Mode::Local(_) | Mode::Split(_) => write_scorecard(&pairs),
        Mode::Update => {
            write_scorecard(&pairs)?;
            let readme = root().join(README);
            let text = std::fs::read_to_string(&readme)?;
            std::fs::write(&readme, replace_table(&text, &table)?)?;
            Ok(())
        }
        Mode::Check => matches_readme(&table),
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
            "the coverage tables in {README} differ from the corpus evaluation; \
             run `cargo xtask eval` and commit the result"
        )
        .into())
    }
}

/// The pinned file of the corpus, downloaded into the build directory
/// unless it is already there, under a name made from its whole path.
fn download(file: &Pinned) -> Result<PathBuf, Error> {
    let name = file.path.replace('/', "-");
    download::pinned(
        &[&format!("{DATASET_URL}/resolve/{REVISION}/{}", file.path)],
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
/// and it is neither a `.documents`, `.contexts` or `.twins` file nor
/// hidden.
fn is_row_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            let rows = name
                .strip_suffix(".jsonl")
                .or_else(|| name.strip_suffix(".jsonl.gz"));
            rows.is_some_and(|stem| {
                ![".documents", ".contexts", ".twins"]
                    .iter()
                    .any(|kind| stem.ends_with(kind))
            }) && !name.starts_with('.')
        })
}

/// The files of a corpus directory whose names end in `ending`: the
/// `.contexts.jsonl` files, which hold the macro definitions of
/// documents, or the `.twins.jsonl` files, whose rows only give the
/// reference TeX of MathML rows.
fn files_ending(path: &Path, ending: &str) -> Result<Vec<PathBuf>, Error> {
    if !path.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let file = entry?.path();
        if file
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(ending) && !name.starts_with('.'))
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

/// The check that converting an output again, from the target format to
/// itself, gives it back.
pub const IDEMPOTENT: &str = "Idempotent";
/// The check that a text output is the text of the LaTeX output of the
/// same formula.
pub const AGREES_WITH_LATEX: &str = "Same as text of LaTeX output";
/// The check that an output of another format than LaTeX, converted to
/// LaTeX, gives the LaTeX output of the same formula.
pub const ROUND_TRIP: &str = "Round trip to LaTeX";

/// The converters of one pair: with the default options, with the
/// labels of lines left out, for the comparison with the reference, and
/// those that the checks of the output use.
struct Converters {
    converter: Converter,
    unlabelled: Converter,
    /// From the target format to itself, when it can be read.
    again: Option<Converter>,
    /// For a target other than LaTeX: from the source to LaTeX.
    to_latex: Option<Converter>,
    /// For the text target: from LaTeX to text, which the text of the
    /// LaTeX output takes.
    from_latex: Option<Converter>,
    /// For another target that the engine reads: from it to LaTeX.
    back_to_latex: Option<Converter>,
}

impl Converters {
    /// The converters of a pair, with `preamble` for a LaTeX source.
    fn of(source: &Source, target: Target, preamble: Option<&str>) -> Option<Self> {
        let sourced = |source: Source| match (source, preamble) {
            (Source::Latex(mut options), Some(preamble)) => {
                mathconv::FormatOptions::set(&mut options, "preamble", OptionValue::Text(preamble));
                Source::Latex(options)
            }
            (source, _) => source,
        };
        let with = |source: Source, target: Target| Converter::new(sourced(source), target).ok();
        let named = |source: &str, target: &str| Converter::from_names(source, target, []).ok();
        let latex = Target::ALL.iter().copied().find(|t| t.name() == "latex");
        let other = target.name() != "latex";
        Some(Self {
            converter: with(source.clone(), target)?,
            unlabelled: with(without_labels(source.clone()), target)?,
            again: named(target.name(), target.name()),
            to_latex: latex
                .filter(|_| other)
                .and_then(|latex| with(source.clone(), latex)),
            from_latex: named("latex", target.name()).filter(|_| target.name() == "text"),
            back_to_latex: named(target.name(), "latex").filter(|_| other),
        })
    }

    /// The same converters, shared.
    fn share(&self) -> Self {
        Self {
            converter: self.converter.clone(),
            unlabelled: self.unlabelled.clone(),
            again: self.again.clone(),
            to_latex: self.to_latex.clone(),
            from_latex: self.from_latex.clone(),
            back_to_latex: self.back_to_latex.clone(),
        }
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

/// The reference TeX of the MathML rows of `files`: the LaTeX twins that
/// they name, found among the rows of `files` and of `twins`. The files
/// are read twice, first for the names, so that only the twins named are
/// kept.
fn read_references(files: &[PathBuf], twins: &[PathBuf]) -> Result<References, Error> {
    let mut wanted = HashSet::new();
    each_row(files, |row| {
        if row.format == "mathml" {
            for twin in row
                .twins
                .iter()
                .flatten()
                .filter(|twin| twin.is_reference())
            {
                wanted.insert((row.source.clone(), twin.id.clone()));
            }
        }
    })?;
    let mut references = References::new();
    if wanted.is_empty() {
        return Ok(references);
    }
    let all: Vec<PathBuf> = files.iter().chain(twins).cloned().collect();
    each_row(&all, |row| {
        let key = (row.source, row.id);
        if row.format == "latex" && wanted.contains(&key) {
            let author = row.written_by.as_deref() == Some("author");
            references.insert(key, (row.formula, author));
        }
    })?;
    Ok(references)
}

/// Calls `visit` with each row of the files.
fn each_row(files: &[PathBuf], mut visit: impl FnMut(RawRow)) -> Result<(), Error> {
    for path in files {
        for line in open(path)?.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let row: RawRow = serde_json::from_str(&line)
                .map_err(|e| format!("{}: not a corpus row: {e}", path.display()))?;
            visit(row);
        }
    }
    Ok(())
}

/// Converts every formula of the corpus files for every supported pair
/// whose source is its format, reading them in chunks so that memory stays
/// bounded. A source and identifier repeated within a file are skipped.
fn evaluate(
    files: &[PathBuf],
    contexts: &Contexts,
    references: &References,
    measure: bool,
) -> Result<Vec<Pair>, Error> {
    let (converters, mut pairs) = pairs();
    // Converters with the preamble of a document, made when first needed.
    let mut with_preamble: std::collections::HashMap<(usize, *const u8), Converters> =
        std::collections::HashMap::new();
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
                let formula = Formula::of(row, contexts, references);
                if seen.insert((formula.source.clone(), formula.id.clone())) {
                    chunk.push(formula);
                }
            }
            if chunk.is_empty() {
                break;
            }
            let mut pick = |index: usize, formula: &Formula| -> Converters {
                let (source, target, base) = &converters[index];
                let Some(preamble) = &formula.preamble else {
                    return base.share();
                };
                with_preamble
                    .entry((index, preamble.as_ptr()))
                    .or_insert_with(|| {
                        Converters::of(source, *target, Some(preamble))
                            .unwrap_or_else(|| base.share())
                    })
                    .share()
            };
            let texts: Vec<Formula> = chunk
                .iter()
                .filter_map(|formula| {
                    let index = converters.iter().position(|(source, target, _)| {
                        source.name() == formula.format && target.name() == "text"
                    })?;
                    Some(formula.as_text(&pick(index, formula), &mut workspace))
                })
                .collect();
            chunk.extend(texts);
            for (index, ((source, _, _), pair)) in converters.iter().zip(&mut pairs).enumerate() {
                let formulas: Vec<&Formula> = chunk
                    .iter()
                    .filter(|formula| formula.format == source.name())
                    .collect();
                if formulas.is_empty() {
                    continue;
                }
                let chosen: Vec<Converters> = formulas
                    .iter()
                    .map(|formula| pick(index, formula))
                    .collect();
                if measure {
                    time(&formulas, &chosen, &mut workspace, pair);
                }
                let outcomes: Vec<Outcome> = formulas
                    .iter()
                    .zip(&chosen)
                    .map(|(formula, converters)| {
                        outcome(converters, pair.target, formula, &mut workspace)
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
                        tally.add(&formula.id, &outcome.codes, &outcome.checks, verdict);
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
        Source::MathMl(options) => Source::MathMl(MathMlSourceOptions {
            drop_labels: true,
            ..options
        }),
        Source::Latex(options) => Source::Latex(LatexSourceOptions {
            drop_labels: true,
            ..options
        }),
        // Text has no labels.
        Source::Text(options) => Source::Text(options),
    }
}

/// Converts a formula. With `reader`, the LaTeX output is converted again
/// as LaTeX, which must give it back unchanged.
fn outcome(
    converters: &Converters,
    target: &str,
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
    let mut checks = Vec::new();
    if let Some(again) = &converters.again {
        let input = as_input(target, &output, display);
        let again = again.convert(&input, workspace).output;
        checks.push((IDEMPOTENT, difference(target, &output, again)));
    }
    if let Some(to_latex) = &converters.to_latex {
        let latex = to_latex.convert(&formula.input, workspace);
        let (latex, latex_display) = (latex.output.to_owned(), latex.display);
        if let Some(from_latex) = &converters.from_latex {
            let input = as_input("latex", &latex, latex_display);
            let through = from_latex.convert(&input, workspace).output;
            checks.push((AGREES_WITH_LATEX, difference(target, &output, through)));
        }
        if let Some(back) = &converters.back_to_latex {
            let input = as_input(target, &output, display);
            let back = back.convert(&input, workspace).output;
            checks.push((ROUND_TRIP, difference("latex", &latex, back)));
        }
    }
    Outcome {
        codes,
        output,
        compared,
        display,
        checks,
    }
}

/// An output of the target format as the input of a conversion from
/// that format: LaTeX of a display formula in display delimiters.
fn as_input(format: &str, output: &str, display: bool) -> String {
    if format == "latex" && display {
        format!("\\[{output}\\]")
    } else {
        output.to_owned()
    }
}

/// None when two outputs of a format are equal, otherwise where they
/// first differ: by LaTeX tokens for LaTeX, by characters otherwise.
fn difference(format: &str, output: &str, other: &str) -> Option<(String, String)> {
    if output == other {
        return None;
    }
    if format == "latex" {
        return Some(reference::first_difference(
            &reference::normalise(output),
            &reference::normalise(other),
        ));
    }
    let at = output
        .char_indices()
        .zip(other.chars())
        .find(|((_, a), b)| a != b)
        .map_or_else(|| output.len().min(other.len()), |((at, _), _)| at);
    let from = |text: &str| -> String {
        let start = (0..=at.min(text.len()))
            .rev()
            .find(|&i| text.is_char_boundary(i))
            .unwrap_or(0);
        text.get(start..)
            .unwrap_or_default()
            .chars()
            .take(24)
            .collect()
    };
    Some((from(output), from(other)))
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
                // tags, which the output compared leaves out too, and
                // the choices that the engine writes in one form.
                let reference = rules::apply_only(tex, &rules::Rule::LATEX);
                let output = outcome.compared.clone();
                (reference.clone_tex(), reference, output.clone(), output)
            } else {
                // The rules apply to both sides: they name what the
                // comparison with a reference of another source leaves
                // aside, such as a style or size that only one side
                // records.
                (
                    rules::apply(tex),
                    rules::apply_for_drawing(tex),
                    rules::apply(&outcome.compared).tex,
                    rules::apply_for_drawing(&outcome.compared).tex,
                )
            }
        });
        if let Some((_, drawn, _, output)) = &rewritten {
            requests.push(json!({ "look": [output, drawn.tex], "display": outcome.display }));
        }
        rewrites.push(rewritten);
    }
    let mut answers = cache.ask(&requests)?.into_iter();
    let mut verdicts = Vec::with_capacity(formulas.len());
    for ((formula, outcome), rewritten) in formulas.iter().zip(outcomes).zip(rewrites) {
        let accepted = answers.next().ok_or("missing answer")?;
        let input = if formula.format == "latex" && formula.tex.is_some() {
            let answer = answers.next().ok_or("missing answer")?;
            Some((rejection(&answer["katex"]), rejection(&answer["mathjax"])))
        } else {
            None
        };
        let reference = match (&formula.tex, rewritten) {
            (Some(tex), Some((spelled, drawn, output, _))) => {
                let looked = answers.next().ok_or("missing answer")?;
                let kind = formula.tex_kind.as_deref().unwrap_or("unspecified");
                Some(Reference {
                    kind: kind.to_owned(),
                    comparison: compare(&looked, outcome, &output, tex, &spelled.tex, &drawn.tex),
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
            preamble: formula.uses_context,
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
fn compare(
    looked: &Value,
    outcome: &Outcome,
    output: &str,
    tex: &str,
    spelled: &str,
    drawn: &str,
) -> Comparison {
    let drawing = match Difference::read(looked) {
        // The reference is the second string of the comparison.
        Err([_, Some(message)]) => return Comparison::Unrenderable(exclusion(&message, tex)),
        Err(_) => return Comparison::OutputRejected,
        Ok(difference) => difference,
    };
    let (output, reference) = (reference::normalise(output), reference::normalise(spelled));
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

/// The README with its coverage tables replaced.
fn replace_table(readme: &str, table: &str) -> Result<String, Error> {
    crate::replace_marked(readme, TABLE_START, TABLE_END, &format!("\n\n{table}\n"))
}
