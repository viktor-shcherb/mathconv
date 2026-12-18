//! The example formulas: one file each in `site/examples/`, named
//! `NN-slug.xml` for MathML, `NN-slug.tex` for LaTeX or `NN-slug.txt` for
//! text, starting with comments that give the name and the options the
//! example is shown with:
//!
//! ```text
//! <!-- name: Carried TeX -->
//! <!-- options: target=latex prefer_carried_tex=true -->
//! <math>…</math>
//! ```
//!
//! A LaTeX example writes the same comments as `% name: …` and
//! `% options: …` lines, and a text example as `# name: …` and
//! `# options: …` lines. The playground offers them all; the converters
//! of the other pages and the conversion pages show those they name by
//! slug.

use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::Error;

pub struct Example {
    pub slug: String,
    pub name: String,
    /// The source format, `mathml`, `latex` or `text`.
    pub source: &'static str,
    pub input: String,
    /// The options to show the example with, by name.
    pub options: Map<String, Value>,
}

impl Example {
    /// The input on one line, as a string literal holds it: MathML with
    /// the indentation between elements removed, LaTeX and text with
    /// their lines joined by spaces.
    pub fn compact(&self) -> String {
        let lines = self.input.lines().map(str::trim);
        if self.source == "mathml" {
            lines.collect()
        } else {
            lines.collect::<Vec<_>>().join(" ")
        }
    }

    /// The language of the input's code blocks.
    pub fn language(&self) -> &'static str {
        match self.source {
            "mathml" => "xml",
            "latex" => "latex",
            _ => "text",
        }
    }
}

/// The source format of each file extension, and how its comments open
/// and close.
const KINDS: [(&str, &str, &str, &str); 3] = [
    ("xml", "mathml", "<!-- ", " -->"),
    ("tex", "latex", "% ", ""),
    ("txt", "text", "# ", ""),
];

/// Reads the examples of `directory` in the order of their numbers.
pub fn load(directory: &Path) -> Result<Vec<Example>, Error> {
    let mut names: Vec<String> = fs::read_dir(directory)?
        .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()?;
    names.sort();
    let mut examples = Vec::new();
    for name in names {
        let (slug, kind) = KINDS
            .iter()
            .find_map(|kind| {
                name.strip_suffix(kind.0)
                    .and_then(|stem| stem.strip_suffix('.'))
                    .map(|stem| (stem, kind))
            })
            .and_then(|(stem, kind)| Some((stem.split_once('-')?, kind)))
            .filter(|((number, _), _)| {
                number.len() == 2 && number.bytes().all(|b| b.is_ascii_digit())
            })
            .map(|((_, slug), kind)| (slug.to_owned(), kind))
            .ok_or_else(|| {
                format!(
                    "site/examples/{name}: name an example NN-slug.xml, NN-slug.tex or NN-slug.txt"
                )
            })?;
        let text = fs::read_to_string(directory.join(&name))?;
        examples.push(
            parse(&slug, kind, &text).map_err(|error| format!("site/examples/{name}: {error}"))?,
        );
    }
    Ok(examples)
}

fn parse(
    slug: &str,
    (_, source, open, close): &(&str, &'static str, &str, &str),
    text: &str,
) -> Result<Example, Error> {
    let mut name = None;
    let mut options = Map::new();
    let mut rest = text;
    while let Some(comment) = rest.strip_prefix(open) {
        let (line, after) = comment.split_once('\n').ok_or("unclosed comment")?;
        let body = line.strip_suffix(close).ok_or("unclosed comment")?;
        if let Some(value) = body.strip_prefix("name: ") {
            name = Some(value.to_owned());
        } else if let Some(list) = body.strip_prefix("options: ") {
            for option in list.split_whitespace() {
                let (key, value) = option
                    .split_once('=')
                    .ok_or_else(|| format!("option `{option}` is not name=value"))?;
                let value = match value {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    text => Value::String(text.to_owned()),
                };
                options.insert(key.to_owned(), value);
            }
        } else {
            return Err(format!("unknown comment `{body}`").into());
        }
        rest = after;
    }
    Ok(Example {
        slug: slug.to_owned(),
        name: name.ok_or("no name comment")?,
        source,
        input: rest.trim_end().to_owned(),
        options,
    })
}

/// The example named by `slug`.
pub fn find<'a>(examples: &'a [Example], slug: &str) -> Result<&'a Example, Error> {
    examples
        .iter()
        .find(|example| example.slug == slug)
        .ok_or_else(|| format!("no example `{slug}` in site/examples").into())
}

/// The module that gives the playground its examples.
pub fn module(examples: &[Example]) -> String {
    let list: Vec<Value> = examples
        .iter()
        .map(|example| {
            let mut entry = Map::new();
            entry.insert("slug".into(), Value::String(example.slug.clone()));
            entry.insert("name".into(), Value::String(example.name.clone()));
            entry.insert("source".into(), Value::String(example.source.to_owned()));
            entry.insert("input".into(), Value::String(example.input.clone()));
            if !example.options.is_empty() {
                entry.insert("options".into(), Value::Object(example.options.clone()));
            }
            Value::Object(entry)
        })
        .collect();
    format!(
        "// The example formulas, written by `cargo xtask site` from site/examples.\n\
         export const EXAMPLES = {};\n",
        Value::Array(list)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_carry_name_options_and_markup() {
        let example = parse(
            "carried",
            &KINDS[0],
            "<!-- name: Carried -->\n<!-- options: target=latex drop_labels=true -->\n<math>\n  <mi>x</mi>\n</math>\n",
        )
        .unwrap();
        assert_eq!(example.name, "Carried");
        assert_eq!(example.source, "mathml");
        assert_eq!(example.options["target"], "latex");
        assert_eq!(example.options["drop_labels"], true);
        assert_eq!(example.input, "<math>\n  <mi>x</mi>\n</math>");
        assert_eq!(example.compact(), "<math><mi>x</mi></math>");
        assert!(parse("x", &KINDS[0], "<!-- nme: X -->\n<math/>").is_err());
        assert!(parse("x", &KINDS[0], "<math/>").is_err());
    }

    #[test]
    fn latex_examples_take_comment_lines() {
        let example = parse(
            "aligned",
            &KINDS[1],
            "% name: Aligned\n\\begin{align}\n  a &= b\n\\end{align}\n",
        )
        .unwrap();
        assert_eq!(
            (example.name.as_str(), example.source),
            ("Aligned", "latex")
        );
        assert_eq!(example.compact(), "\\begin{align} a &= b \\end{align}");
        assert!(parse("x", &KINDS[1], "x").is_err());
    }

    #[test]
    fn text_examples_take_comment_lines() {
        let example = parse("cases", &KINDS[2], "# name: Cases\n{x, x >= 0; -x, x < 0\n").unwrap();
        assert_eq!((example.name.as_str(), example.source), ("Cases", "text"));
        assert_eq!(example.input, "{x, x >= 0; -x, x < 0");
        assert_eq!(example.language(), "text");
        assert!(parse("x", &KINDS[2], "x").is_err());
    }
}
