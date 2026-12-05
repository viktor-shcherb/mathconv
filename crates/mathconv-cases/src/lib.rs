//! The test case format: reading case files and converting their inputs.
//!
//! The case runner and `cargo xtask` read cases through this crate, so
//! the format has one definition.

#[cfg(feature = "checks")]
pub mod checks;

use std::path::{Path, PathBuf};

use mathconv::{
    Conversion, Converter, Delimiters, FORMATS, NameError, OptionValue, Role, Workspace,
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
    /// The source format.
    pub source: String,
    /// Whether the target format is LaTeX.
    pub latex_target: bool,
    /// The markers around the LaTeX output.
    pub delimiters: Delimiters,
    /// The converter the case asks for; none when this build of the
    /// engine leaves out one of its formats.
    converter: Option<Converter>,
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
        let source = string(&document, "source")?
            .unwrap_or(declared_default(Role::Source))
            .to_owned();
        let target = string(&document, "target")?.unwrap_or(declared_default(Role::Target));
        let latex_target = target == "latex";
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
            source,
            latex_target,
            delimiters,
            converter,
        })
    }

    /// The converter the case asks for; none when this build of the
    /// engine leaves out one of its formats, so that the case does not
    /// apply.
    pub fn converter(&self) -> Option<&Converter> {
        self.converter.as_ref()
    }

    /// Converts the input of the case with `converter`, the case's own.
    pub fn convert(&self, converter: &Converter, workspace: &mut Workspace) -> Outcome {
        Outcome::of(&converter.convert(&self.input, workspace))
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

/// The converter a case asks for, none when this build leaves out one of
/// its formats, and the delimiters it asks for.
fn converter(case: &DocumentMut) -> Result<(Option<Converter>, Delimiters), String> {
    let mut options = Vec::new();
    let mut delimiters = Delimiters::default();
    if let Some(table) = case.get("options") {
        let table = table.as_table_like().ok_or("`options` must be a table")?;
        for (name, value) in table.iter() {
            let value = if let Some(flag) = value.as_bool() {
                OptionValue::Bool(flag)
            } else if let Some(text) = value.as_str() {
                OptionValue::Text(text)
            } else {
                OptionValue::Other
            };
            if let ("delimiters", OptionValue::Text(chosen)) = (name, value) {
                delimiters = Delimiters::from_name(chosen).unwrap_or_default();
            }
            options.push((name, value));
        }
    }
    let converter = Converter::from_names(
        string(case, "source")?.unwrap_or(declared_default(Role::Source)),
        string(case, "target")?.unwrap_or(declared_default(Role::Target)),
        options,
    );
    match converter {
        Ok(converter) => Ok((Some(converter), delimiters)),
        Err(NameError::NotBuilt { .. }) => Ok((None, delimiters)),
        Err(error) => Err(error.to_string()),
    }
}

/// The format a case without a `source` or `target` field converts from
/// or to: the first of its role that the engine declares, as in the
/// bindings, whether this build has it or not.
fn declared_default(role: Role) -> &'static str {
    FORMATS
        .iter()
        .find(|format| format.role == role)
        .map_or("", |format| format.name)
}
