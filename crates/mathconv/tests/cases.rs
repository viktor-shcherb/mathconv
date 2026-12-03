//! The test case runner: runs every case in `tests/cases/` as its own
//! test, named by its path without the extension, such as
//! `token/identifier-one-letter-italic`.
//!
//! With `MATHCONV_BLESS` set, a case whose output differs from its
//! `expected` field gets the field rewritten from the output instead of
//! failing; every other check still applies.

use std::path::{Path, PathBuf};

use libtest_mimic::{Arguments, Failed, Trial};
use mathconv::{Converter, Delimiters, LatexOptions, MathMlOptions, Source, Target, Workspace};
use toml_edit::{DocumentMut, Item, Value};

const FIELDS: [&str; 10] = [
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
];

fn main() {
    let arguments = Arguments::from_args();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cases");
    let bless = std::env::var_os("MATHCONV_BLESS").is_some();
    let trials = match load(&root, bless) {
        Ok(trials) => trials,
        Err(error) => vec![Trial::test("cases", move || Err(error.into()))],
    };
    libtest_mimic::run(&arguments, trials).exit();
}

fn load(root: &Path, bless: bool) -> Result<Vec<Trial>, String> {
    let tags_path = root.join("tags.toml");
    let tags = read(&tags_path)?;
    let tags: Vec<String> = tags.iter().map(|(name, _)| name.to_owned()).collect();
    let mut paths = Vec::new();
    collect(root, &mut paths)?;
    paths.sort();
    Ok(paths
        .into_iter()
        .filter(|path| *path != tags_path)
        .map(|path| {
            let name = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .with_extension("")
                .to_string_lossy()
                .replace('\\', "/");
            let tags = tags.clone();
            Trial::test(name, move || run(&path, &tags, bless).map_err(Failed::from))
        })
        .collect())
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

fn read(path: &Path) -> Result<DocumentMut, String> {
    std::fs::read_to_string(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .parse()
        .map_err(|e| format!("{}: {e}", path.display()))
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

/// The converter a case asks for.
fn converter(case: &DocumentMut) -> Result<Converter, String> {
    let mut prefer_carried_tex = false;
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
        "mathml" => Source::MathMl(MathMlOptions { prefer_carried_tex }),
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
    Converter::new(source, target).map_err(|error| error.to_string())
}

/// The parts of a result that every conversion of the same input must
/// reproduce.
#[derive(Debug, PartialEq)]
struct Outcome {
    output: String,
    display: bool,
    taken_from: &'static str,
    fallbacks: Vec<(&'static str, String)>,
}

fn convert(converter: Converter, input: &str, workspace: &mut Workspace) -> Outcome {
    let result = converter.convert(input, workspace);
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

fn run(path: &Path, known_tags: &[String], bless: bool) -> Result<(), String> {
    let mut case = read(path)?;
    if let Some((field, _)) = case.iter().find(|(field, _)| !FIELDS.contains(field)) {
        return Err(format!("unknown field `{field}`"));
    }
    let input = string(&case, "input")?
        .ok_or("`input` is required")?
        .to_owned();
    let expected = string(&case, "expected")?.ok_or("`expected` is required")?;
    if string(&case, "origin")?.is_none_or(str::is_empty) {
        return Err("`origin` is required".into());
    }
    let tags = strings(&case, "tags")?;
    if tags.is_empty() {
        return Err("`tags` needs at least one tag".into());
    }
    if let Some(tag) = tags
        .iter()
        .find(|tag| !known_tags.iter().any(|known| known == *tag))
    {
        return Err(format!(
            "tag `{tag}` is not listed in tests/cases/tags.toml"
        ));
    }
    let converter = converter(&case)?;

    let mut workspace = Workspace::new();
    let outcome = convert(converter, &input, &mut workspace);
    if convert(converter, &input, &mut workspace) != outcome
        || convert(converter, &input, &mut Workspace::new()) != outcome
    {
        return Err("converting the input again gives a different result".into());
    }
    if has_raw_tag(&outcome.output) {
        return Err(format!(
            "the output contains a raw tag: {:?}",
            outcome.output
        ));
    }
    let display = match case.get("display") {
        None => false,
        Some(item) => item.as_bool().ok_or("`display` must be a boolean")?,
    };
    if outcome.display != display {
        return Err(format!(
            "display flag {}, expected {display}",
            outcome.display
        ));
    }
    let taken_from = string(&case, "taken_from")?.unwrap_or("markup");
    if outcome.taken_from != taken_from {
        return Err(format!(
            "taken from {}, expected {taken_from}",
            outcome.taken_from
        ));
    }
    let codes: Vec<&str> = outcome.fallbacks.iter().map(|(code, _)| *code).collect();
    let expected_codes = strings(&case, "fallbacks")?;
    if codes != expected_codes {
        return Err(format!(
            "fallbacks {:?}, expected {expected_codes:?}",
            outcome.fallbacks
        ));
    }
    if outcome.output != expected {
        if !bless {
            return Err(format!(
                "output differs\n  expected: {expected}\n  actual:   {}",
                outcome.output
            ));
        }
        case.insert("expected", Item::Value(toml_string(&outcome.output)?));
        std::fs::write(path, case.to_string()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A TOML string holding `text`: a literal string where the text allows
/// one, so that backslashes stay as they are.
fn toml_string(text: &str) -> Result<Value, String> {
    let literal = if !text.contains(['\'', '\n', '\r']) {
        format!("'{text}'")
    } else if !text.contains("'''") && !text.ends_with('\'') {
        format!("'''{text}'''")
    } else {
        return Ok(text.into());
    };
    let mut value: Value = literal.parse().map_err(|e| format!("{e}"))?;
    value.decor_mut().set_prefix(" ");
    Ok(value)
}

/// Whether text contains `<` followed by a letter, `/`, `!` or `?`.
fn has_raw_tag(text: &str) -> bool {
    text.chars().zip(text.chars().skip(1)).any(|(first, next)| {
        first == '<' && (next.is_alphabetic() || matches!(next, '/' | '!' | '?'))
    })
}
