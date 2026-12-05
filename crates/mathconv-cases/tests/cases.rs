//! The test case runner: runs every case in `tests/cases/` as its own
//! test, named by its path without the extension, such as
//! `token/identifier-one-letter-italic`.
//!
//! With `MATHCONV_BLESS` set, a case whose output differs from its
//! `expected` field gets the field rewritten from the output instead of
//! failing; every other check still applies.

use std::path::Path;

use libtest_mimic::{Arguments, Failed, Trial};
use mathconv::Workspace;
use mathconv_cases::checks::double_script;
use mathconv_cases::{Case, case_paths};
use toml_edit::{Item, Value};

fn main() {
    let mut arguments = Arguments::from_args();
    // With thousands of cases, a line per case hides the failures; the
    // runner reports only those unless a format is asked for.
    if arguments.format.is_none() {
        arguments.quiet = true;
    }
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
    let tags: Vec<String> = std::fs::read_to_string(&tags_path)
        .map_err(|e| format!("{}: {e}", tags_path.display()))?
        .parse::<toml_edit::DocumentMut>()
        .map_err(|e| format!("{}: {e}", tags_path.display()))?
        .iter()
        .map(|(name, _)| name.to_owned())
        .collect();
    Ok(case_paths(root)?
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
            // A case of a format that this build leaves out is ignored.
            let ignored = Case::read(&path).is_ok_and(|case| case.converter().is_none());
            Trial::test(name, move || run(&path, &tags, bless).map_err(Failed::from))
                .with_ignored_flag(ignored)
        })
        .collect())
}

fn run(path: &Path, known_tags: &[String], bless: bool) -> Result<(), String> {
    let mut case = Case::read(path)?;
    if let Some(tag) = case
        .tags
        .iter()
        .find(|tag| !known_tags.iter().any(|known| known == *tag))
    {
        return Err(format!(
            "tag `{tag}` is not listed in tests/cases/tags.toml"
        ));
    }
    let converter = case
        .converter()
        .ok_or("the case needs a format that this build leaves out")?;

    let mut workspace = Workspace::new();
    let outcome = case.convert(converter, &mut workspace);
    if case.convert(converter, &mut workspace) != outcome
        || case.convert(converter, &mut Workspace::new()) != outcome
    {
        return Err("converting the input again gives a different result".into());
    }
    let conversion = converter.convert(&case.input, &mut workspace);
    let unaccounted: Vec<&str> = conversion.unaccounted().collect();
    if !unaccounted.is_empty() {
        return Err(format!(
            "characters neither written nor removed by a named step: {unaccounted:?}"
        ));
    }
    if has_raw_tag(&outcome.output) {
        return Err(format!(
            "the output contains a raw tag: {:?}",
            outcome.output
        ));
    }
    if case.latex_target
        && outcome.taken_from == "markup"
        && let Some(at) = double_script(&outcome.output)
    {
        return Err(format!(
            "the output has a second script on one item at byte {at}: {:?}",
            outcome.output
        ));
    }
    if outcome.display != case.display {
        return Err(format!(
            "display flag {}, expected {}",
            outcome.display, case.display
        ));
    }
    if outcome.taken_from != case.taken_from {
        return Err(format!(
            "taken from {}, expected {}",
            outcome.taken_from, case.taken_from
        ));
    }
    let codes: Vec<&str> = outcome.fallbacks.iter().map(|(code, _)| *code).collect();
    if codes != case.fallbacks {
        return Err(format!(
            "fallbacks {:?}, expected {:?}",
            outcome.fallbacks, case.fallbacks
        ));
    }
    if outcome.output != case.expected {
        if !bless {
            return Err(format!(
                "output differs\n  expected: {}\n  actual:   {}",
                case.expected, outcome.output
            ));
        }
        case.document
            .insert("expected", Item::Value(toml_string(&outcome.output)?));
        std::fs::write(path, case.document.to_string()).map_err(|e| e.to_string())?;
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
