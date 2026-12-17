//! The benchmark set and the pairs of formats it is converted between.
//! The driver and the allocation test share this code.

use std::fs;
use std::path::Path;

use mathconv::{Converter, Source, Target};

/// One benchmark file: a name, the source format of its formulas and the
/// formulas, one per line of the file.
pub struct FormulaFile {
    /// The file name, such as `tokens-small.txt`, with the directory of
    /// its format before it when that is not the default source, such as
    /// `latex/typical.txt`.
    pub name: String,
    /// The source format, such as `mathml`.
    pub source: &'static str,
    pub formulas: Vec<String>,
}

impl FormulaFile {
    /// Whether the pair converts this file: its source is the file's.
    #[must_use]
    pub fn is_for(&self, pair: &Pair) -> bool {
        pair.source == self.source
    }
}

/// A source format paired with a target format.
pub struct Pair {
    /// The pair as it is written in reports, such as `mathml-latex`.
    pub name: String,
    /// The source format, such as `mathml`.
    pub source: &'static str,
    pub converter: Converter,
}

/// Every source-to-target pair the engine lists, each with its default
/// options. A new format joins the benchmark when the engine lists it.
///
/// # Errors
///
/// Fails when a converter cannot be made from the listed formats.
pub fn pairs() -> Result<Vec<Pair>, String> {
    let mut pairs = Vec::new();
    for source in Source::ALL {
        for target in Target::ALL {
            let converter =
                Converter::new(source.clone(), *target).map_err(|error| error.to_string())?;
            pairs.push(Pair {
                name: format!("{}-{}", source.name(), target.name()),
                source: source.name(),
                converter,
            });
        }
    }
    Ok(pairs)
}

/// Reads the benchmark set of a directory: every `.txt` file in it, of the
/// default source format, then every `.txt` file of the directory named
/// after each other source format, in name order.
///
/// # Errors
///
/// Fails when the directory or a file cannot be read.
pub fn load(directory: &Path) -> Result<Vec<FormulaFile>, String> {
    let mut files = Vec::new();
    for (index, source) in Source::ALL.iter().enumerate() {
        let (folder, prefix) = if index == 0 {
            (directory.to_owned(), String::new())
        } else {
            (directory.join(source.name()), format!("{}/", source.name()))
        };
        if index > 0 && !folder.is_dir() {
            continue;
        }
        for name in text_files(&folder)? {
            let text = fs::read_to_string(folder.join(&name))
                .map_err(|error| format!("{}: {error}", folder.display()))?;
            files.push(FormulaFile {
                name: format!("{prefix}{name}"),
                source: source.name(),
                formulas: text.lines().map(str::to_owned).collect(),
            });
        }
    }
    Ok(files)
}

/// The names of the `.txt` files of a directory, in name order.
fn text_files(directory: &Path) -> Result<Vec<String>, String> {
    let describe = |error: std::io::Error| format!("{}: {error}", directory.display());
    let mut names = Vec::new();
    for entry in fs::read_dir(directory).map_err(describe)? {
        let name = entry.map_err(describe)?.file_name();
        let name = name.to_string_lossy();
        if Path::new(&*name)
            .extension()
            .is_some_and(|extension| extension == "txt")
        {
            names.push(name.into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// A formula of one element and a formula of the typical size, the median
/// of the benchmark set, in a source format.
#[must_use]
pub fn samples(source: &str) -> (&'static str, &'static str) {
    match source {
        "latex" | "text" => ("x", "x^2 + 1"),
        _ => (
            "<math><mi>x</mi></math>",
            "<math><msup><mi>x</mi><mn>2</mn></msup><mo>+</mo><mn>1</mn></math>",
        ),
    }
}
