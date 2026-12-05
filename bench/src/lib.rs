//! The benchmark set and the pairs of formats it is converted between.
//! The driver and the allocation test share this code.

use std::fs;
use std::path::Path;

use mathconv::{Converter, Source, Target};

/// One benchmark file: a name and its formulas, one per line of the file.
pub struct FormulaFile {
    /// The file name, such as `tokens-small.txt`.
    pub name: String,
    pub formulas: Vec<String>,
}

/// A source format paired with a target format.
pub struct Pair {
    /// The pair as it is written in reports, such as `mathml-latex`.
    pub name: String,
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
            let converter = Converter::new(*source, *target).map_err(|error| error.to_string())?;
            pairs.push(Pair {
                name: format!("{}-{}", source.name(), target.name()),
                converter,
            });
        }
    }
    Ok(pairs)
}

/// Reads every `.txt` file of a directory, in name order.
///
/// # Errors
///
/// Fails when the directory or a file cannot be read.
pub fn load(directory: &Path) -> Result<Vec<FormulaFile>, String> {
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
    names
        .into_iter()
        .map(|name| {
            let text = fs::read_to_string(directory.join(&name)).map_err(describe)?;
            let formulas = text.lines().map(str::to_owned).collect();
            Ok(FormulaFile { name, formulas })
        })
        .collect()
}
