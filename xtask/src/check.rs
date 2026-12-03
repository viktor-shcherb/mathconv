//! `cargo xtask check`: every check a change must pass, one step each.

use std::process::Command;

use crate::{Error, root, run as run_command, tables};

type Step = fn() -> Result<(), Error>;

/// The checks, in the order they run. A check is one entry here.
const STEPS: &[(&str, Step)] = &[
    ("format", format),
    ("lints", lints),
    ("tests", tests),
    ("tables", || tables::run(true)),
    ("wording", wording),
    ("commit messages", commit_messages),
];

/// Runs every step and reports each failure; fails if any step failed.
pub fn run() -> Result<(), Error> {
    let mut failed = Vec::new();
    for (name, step) in STEPS {
        eprintln!("check: {name}");
        if let Err(error) = step() {
            eprintln!("check: {name} failed: {error}");
            failed.push(*name);
        }
    }
    if failed.is_empty() {
        eprintln!("check: all passed");
        Ok(())
    } else {
        Err(format!("failed checks: {}", failed.join(", ")).into())
    }
}

fn format() -> Result<(), Error> {
    run_command("cargo", &["fmt", "--all", "--check"])
}

fn lints() -> Result<(), Error> {
    run_command(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--quiet",
            "--",
            "--deny",
            "warnings",
        ],
    )
}

fn tests() -> Result<(), Error> {
    run_command("cargo", &["test", "--workspace", "--quiet"])
}

/// The list of rejected wording, relative to the repository root.
const BANNED_WORDS: &str = "xtask/banned-words.txt";

/// No tracked file contains wording from the banned list, and no name in
/// code contrasts with a replaced thing through a part `new` or `old`.
fn wording() -> Result<(), Error> {
    let list = std::fs::read_to_string(root().join(BANNED_WORDS))?;
    let banned: Vec<&str> = list
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    let mut problems = Vec::new();
    for path in git(&["ls-files", "-z"])?.split('\0') {
        if path.is_empty() || path == BANNED_WORDS {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root().join(path)) else {
            continue;
        };
        let code = [".rs", ".py", ".pyi"].iter().any(|ext| path.ends_with(ext));
        for (number, line) in text.lines().enumerate() {
            for entry in &banned {
                if contains_entry(line, entry) {
                    problems.push(format!("{path}:{}: `{entry}`", number + 1));
                }
            }
            if code {
                for name in contrasting_names(&without_literals(line)) {
                    problems.push(format!("{path}:{}: name `{name}`", number + 1));
                }
            }
        }
    }
    report(&problems)
}

/// Whether a line contains a list entry. An entry with an uppercase
/// letter matches exactly; any other matches without regard to case.
/// Both match only as whole words.
fn contains_entry(line: &str, entry: &str) -> bool {
    let exact = entry.chars().any(char::is_uppercase);
    let (haystack, needle) = if exact {
        (line.to_owned(), entry.to_owned())
    } else {
        (line.to_lowercase(), entry.to_lowercase())
    };
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    haystack.match_indices(&needle).any(|(start, found)| {
        !word(haystack[..start].chars().next_back())
            && !word(haystack[start + found.len()..].chars().next())
    })
}

/// A line of code without its comment and the contents of its string
/// literals, which hold no names.
fn without_literals(line: &str) -> String {
    let mut code = String::new();
    let mut in_string = false;
    let mut previous = ' ';
    for character in line.chars() {
        if in_string {
            if character == '"' && previous != '\\' {
                in_string = false;
                code.push('"');
            }
        } else if character == '/' && previous == '/' {
            code.pop();
            break;
        } else {
            in_string = character == '"';
            code.push(character);
        }
        previous = character;
    }
    code
}

/// Names such as `new_parser` or `OldWriter`: identifiers of several
/// parts where one part is `new` or `old`.
fn contrasting_names(line: &str) -> Vec<&str> {
    line.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|name| {
            let parts = name_parts(name);
            parts.len() > 1
                && parts.iter().any(|part| {
                    part.eq_ignore_ascii_case("new") || part.eq_ignore_ascii_case("old")
                })
        })
        .collect()
}

/// Splits an identifier at underscores and at lowercase-to-uppercase steps.
fn name_parts(name: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    for piece in name.split('_').filter(|piece| !piece.is_empty()) {
        let mut start = 0;
        let mut previous_lower = false;
        for (index, character) in piece.char_indices() {
            if character.is_uppercase() && previous_lower {
                parts.push(&piece[start..index]);
                start = index;
            }
            previous_lower = character.is_lowercase() || character.is_ascii_digit();
        }
        parts.push(&piece[start..]);
    }
    parts
}

/// No commit carries a trailer or a line crediting a tool.
fn commit_messages() -> Result<(), Error> {
    let log = git(&["log", "--format=%H%x00%(trailers:only,unfold)%x00%B%x00"])?;
    let mut fields = log.split('\0');
    let mut problems = Vec::new();
    while let (Some(hash), Some(trailers), Some(body)) =
        (fields.next(), fields.next(), fields.next())
    {
        let hash = hash.trim();
        if hash.is_empty() {
            break;
        }
        let short = hash.get(..12).unwrap_or(hash);
        for trailer in trailers.lines().filter(|line| !line.trim().is_empty()) {
            problems.push(format!("{short}: trailer `{}`", trailer.trim()));
        }
        for line in body.lines() {
            if credits(&line.trim().to_lowercase()) {
                problems.push(format!("{short}: credit line `{}`", line.trim()));
            }
        }
    }
    report(&problems)
}

/// Whether a lowercase line has the shape of a credit: `something-by:`
/// anywhere in the message, or a line that starts with `generated with`.
fn credits(line: &str) -> bool {
    line.starts_with("generated with")
        || line.split_once(':').is_some_and(|(key, _)| {
            key.ends_with("-by") && key.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
}

fn git(arguments: &[&str]) -> Result<String, Error> {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(root())
        .output()?;
    if !output.status.success() {
        return Err(format!("`git {}` failed", arguments.join(" ")).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn report(problems: &[String]) -> Result<(), Error> {
    for problem in problems {
        eprintln!("  {problem}");
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("{} problems", problems.len()).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_match_whole_words() {
        assert!(contains_entry("a striped zebra", "zebra"));
        assert!(contains_entry("Zebra", "zebra"));
        assert!(!contains_entry("zebras", "zebra"));
        assert!(contains_entry("// ZEBRA: x", "ZEBRA"));
        assert!(!contains_entry("clippy::zebra", "ZEBRA"));
        assert!(contains_entry("two zebras here", "zebras here"));
    }

    #[test]
    fn contrasting_names_are_found() {
        assert_eq!(
            contrasting_names("let new_parser = Workspace::new();"),
            ["new_parser"]
        );
        assert_eq!(contrasting_names("struct OldWriter;"), ["OldWriter"]);
        assert_eq!(contrasting_names("fn newline(renew: bool)"), [""; 0]);
        assert_eq!(
            without_literals("let a = \"new_parser\"; // OldWriter"),
            "let a = \"\"; "
        );
    }

    #[test]
    fn credit_lines_are_found() {
        assert!(credits("reviewed-by: someone"));
        assert!(credits("generated with some tool"));
        assert!(!credits("the parser: reads by bytes"));
        assert!(!credits("tables generated by the generator"));
    }
}
