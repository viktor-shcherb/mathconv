//! The test case format: reading case files and converting their inputs.
//!
//! The case runner and `cargo xtask` read cases through this crate, so
//! the format has one definition.

#[cfg(feature = "checks")]
pub mod checks;

use std::path::{Path, PathBuf};

use mathconv::{
    Conversion, Converter, Delimiters, LatexOptions, MathMlOptions, Source, Target, Workspace,
};
use toml_edit::DocumentMut;

const FIELDS: [&str; 11] = [
    "input",
    "expected",
    "tags",
    "origin",
    "source",
    "target",
    "options",
    "display",
    "taken_from",
    "fallbacks",
    "reference",
];

/// The parts of a result that every conversion of the same input must
/// reproduce.
#[derive(Debug, PartialEq)]
pub struct Outcome {
    pub output: String,
    pub display: bool,
    pub taken_from: &'static str,
    pub fallbacks: Vec<(&'static str, String)>,
}

impl Outcome {
    /// The outcome of a conversion.
    pub fn of(result: &Conversion) -> Self {
        Outcome {
            output: result.output.to_owned(),
            display: result.display,
            taken_from: result.taken_from.name(),
            fallbacks: result
                .fallbacks
                .iter()
                .map(|fallback| (fallback.code.name(), fallback.detail.to_owned()))
                .collect(),
        }
    }
}

/// One test case, read and checked for well-formedness.
pub struct Case {
    /// The case file as written, which blessing edits.
    pub document: DocumentMut,
    pub input: String,
    pub expected: String,
    pub tags: Vec<String>,
    /// The expected display flag.
    pub display: bool,
    pub taken_from: String,
    /// The expected fallback codes in order.
    pub fallbacks: Vec<String>,
    /// A reference TeX that the output must match.
    pub reference: Option<String>,
    /// Whether the target format is LaTeX.
    pub latex_target: bool,
    /// The markers around the LaTeX output.
    pub delimiters: Delimiters,
    converter: Converter,
}

impl Case {
    /// Reads the case file at `path`.
    ///
    /// # Errors
    ///
    /// Returns a message when the file cannot be read or does not follow
    /// the case format.
    pub fn read(path: &Path) -> Result<Case, String> {
        let document: DocumentMut = std::fs::read_to_string(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .parse()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some((field, _)) = document.iter().find(|(field, _)| !FIELDS.contains(field)) {
            return Err(format!("unknown field `{field}`"));
        }
        let input = string(&document, "input")?
            .ok_or("`input` is required")?
            .to_owned();
        let expected = string(&document, "expected")?
            .ok_or("`expected` is required")?
            .to_owned();
        if string(&document, "origin")?.is_none_or(str::is_empty) {
            return Err("`origin` is required".into());
        }
        let tags: Vec<String> = strings(&document, "tags")?
            .into_iter()
            .map(str::to_owned)
            .collect();
        if tags.is_empty() {
            return Err("`tags` needs at least one tag".into());
        }
        let display = match document.get("display") {
            None => false,
            Some(item) => item.as_bool().ok_or("`display` must be a boolean")?,
        };
        let taken_from = string(&document, "taken_from")?
            .unwrap_or("markup")
            .to_owned();
        let fallbacks = strings(&document, "fallbacks")?
            .into_iter()
            .map(str::to_owned)
            .collect();
        let reference = string(&document, "reference")?.map(str::to_owned);
        let latex_target = string(&document, "target")?.unwrap_or("latex") == "latex";
        let (converter, delimiters) = converter(&document)?;
        Ok(Case {
            document,
            input,
            expected,
            tags,
            display,
            taken_from,
            fallbacks,
            reference,
            latex_target,
            delimiters,
            converter,
        })
    }

    /// The converter the case asks for.
    pub fn converter(&self) -> Converter {
        self.converter
    }

    /// Converts the input of the case.
    pub fn convert(&self, workspace: &mut Workspace) -> Outcome {
        Outcome::of(&self.converter.convert(&self.input, workspace))
    }
}

/// The paths of all case files under `root`, sorted.
///
/// # Errors
///
/// Returns a message when a directory cannot be read.
pub fn case_paths(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    collect(root, &mut paths)?;
    paths.sort();
    Ok(paths)
}

fn collect(directory: &Path, paths: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(directory).map_err(|e| format!("{}: {e}", directory.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            collect(&path, paths)?;
        } else if path.extension().is_some_and(|ext| ext == "toml") {
            paths.push(path);
        }
    }
    Ok(())
}

fn string<'a>(case: &'a DocumentMut, field: &str) -> Result<Option<&'a str>, String> {
    match case.get(field) {
        None => Ok(None),
        Some(item) => item
            .as_str()
            .map(Some)
            .ok_or_else(|| format!("`{field}` must be a string")),
    }
}

fn strings<'a>(case: &'a DocumentMut, field: &str) -> Result<Vec<&'a str>, String> {
    let Some(item) = case.get(field) else {
        return Ok(Vec::new());
    };
    let error = || format!("`{field}` must be an array of strings");
    item.as_array()
        .ok_or_else(error)?
        .iter()
        .map(|value| value.as_str().ok_or_else(error))
        .collect()
}

/// The converter a case asks for, and the delimiters it asks for.
fn converter(case: &DocumentMut) -> Result<(Converter, Delimiters), String> {
    let mut prefer_carried_tex = false;
    let mut drop_labels = false;
    let mut delimiters = None;
    if let Some(options) = case.get("options") {
        let options = options.as_table_like().ok_or("`options` must be a table")?;
        for (name, value) in options.iter() {
            match name {
                "prefer_carried_tex" => {
                    prefer_carried_tex = value
                        .as_bool()
                        .ok_or("`prefer_carried_tex` must be a boolean")?;
                }
                "drop_labels" => {
                    drop_labels = value.as_bool().ok_or("`drop_labels` must be a boolean")?;
                }
                "delimiters" => {
                    delimiters = Some(
                        value
                            .as_str()
                            .and_then(Delimiters::from_name)
                            .ok_or("`delimiters` must be none, dollar or paren")?,
                    );
                }
                _ => return Err(format!("unknown option `{name}`")),
            }
        }
    }
    let source = match string(case, "source")?.unwrap_or("mathml") {
        "mathml" => Source::MathMl(MathMlOptions {
            prefer_carried_tex,
            drop_labels,
        }),
        other => return Err(format!("unknown source format `{other}`")),
    };
    let target = match (string(case, "target")?.unwrap_or("latex"), delimiters) {
        ("latex", delimiters) => Target::Latex(LatexOptions {
            delimiters: delimiters.unwrap_or_default(),
        }),
        ("text", None) => Target::Text,
        ("text", Some(_)) => return Err("`delimiters` does not belong to the text target".into()),
        (other, _) => return Err(format!("unknown target format `{other}`")),
    };
    let converter = Converter::new(source, target).map_err(|error| error.to_string())?;
    Ok((converter, delimiters.unwrap_or_default()))
}
