//! The example formulas: one file each in `site/examples/`, named
//! `NN-slug.xml`, starting with comments that give the name and the
//! options the example is shown with:
//!
//! ```text
//! <!-- name: Carried TeX -->
//! <!-- options: target=latex prefer_carried_tex=true -->
//! <math>…</math>
//! ```
//!
//! The playground offers them all; the converters of the other pages and
//! the conversion pages show those they name by slug.

use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::Error;

pub struct Example {
    pub slug: String,
    pub name: String,
    pub mathml: String,
    /// The options to show the example with, by name.
    pub options: Map<String, Value>,
}

impl Example {
    /// The MathML on one line, with the indentation between elements
    /// removed, as a string literal holds it.
    pub fn compact(&self) -> String {
        self.mathml.lines().map(str::trim).collect()
    }
}

/// Reads the examples of `directory` in the order of their numbers.
pub fn load(directory: &Path) -> Result<Vec<Example>, Error> {
    let mut names: Vec<String> = fs::read_dir(directory)?
        .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()?;
    names.sort();
    let mut examples = Vec::new();
    for name in names {
        let slug = name
            .strip_suffix(".xml")
            .and_then(|stem| stem.split_once('-'))
            .filter(|(number, _)| number.len() == 2 && number.bytes().all(|b| b.is_ascii_digit()))
            .map(|(_, slug)| slug.to_owned())
            .ok_or_else(|| format!("site/examples/{name}: name an example NN-slug.xml"))?;
        let text = fs::read_to_string(directory.join(&name))?;
        examples
            .push(parse(&slug, &text).map_err(|error| format!("site/examples/{name}: {error}"))?);
    }
    Ok(examples)
}

fn parse(slug: &str, text: &str) -> Result<Example, Error> {
    let mut name = None;
    let mut options = Map::new();
    let mut rest = text;
    while let Some(comment) = rest.strip_prefix("<!-- ") {
        let (body, after) = comment.split_once(" -->\n").ok_or("unclosed comment")?;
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
        mathml: rest.trim_end().to_owned(),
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
            entry.insert("mathml".into(), Value::String(example.mathml.clone()));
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
            "<!-- name: Carried -->\n<!-- options: target=latex drop_labels=true -->\n<math>\n  <mi>x</mi>\n</math>\n",
        )
        .unwrap();
        assert_eq!(example.name, "Carried");
        assert_eq!(example.options["target"], "latex");
        assert_eq!(example.options["drop_labels"], true);
        assert_eq!(example.mathml, "<math>\n  <mi>x</mi>\n</math>");
        assert_eq!(example.compact(), "<math><mi>x</mi></math>");
        assert!(parse("x", "<!-- nme: X -->\n<math/>").is_err());
        assert!(parse("x", "<math/>").is_err());
    }
}
