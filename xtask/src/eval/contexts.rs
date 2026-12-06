//! The macro definitions of the documents of a corpus, from its
//! `.contexts.jsonl` files: one record per document, which a LaTeX row
//! names by its `document_context` field.

use std::collections::HashMap;
use std::io::BufRead;
use std::path::PathBuf;
use std::rc::Rc;

use serde::Deserialize;

use super::open;
use crate::Error;

/// The documents of a corpus, by the identifier of their record.
pub type Contexts = HashMap<String, Rc<Document>>;

/// The definitions of one document.
pub struct Document {
    /// The definitions as LaTeX, for the `preamble` option.
    pub preamble: Rc<str>,
    /// Each definition by name, as the renderers take it, with its body.
    definitions: Vec<(String, String, String)>,
}

impl Document {
    /// The definitions that a formula uses, directly or through other
    /// definitions, written so that both renderers accept them: `\def`,
    /// which replaces a command the renderer already has, where a
    /// document writes `\newcommand` or `\renewcommand`.
    pub fn for_renderers(&self, formula: &str) -> String {
        let mut used = vec![false; self.definitions.len()];
        let mut texts = vec![formula];
        while let Some(text) = texts.pop() {
            for (index, (name, _, body)) in self.definitions.iter().enumerate() {
                if !used[index] && uses(text, name) {
                    used[index] = true;
                    texts.push(body);
                }
            }
        }
        let mut out = String::new();
        for ((_, written, _), used) in self.definitions.iter().zip(used) {
            if used {
                out.push_str(written);
                out.push('\n');
            }
        }
        out
    }
}

/// Whether `text` holds the command `name` as a whole control word.
fn uses(text: &str, name: &str) -> bool {
    let word = name.ends_with(|c: char| c.is_ascii_alphabetic());
    text.match_indices(name).any(|(at, _)| {
        !word
            || !text
                .get(at + name.len()..)
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic()))
    })
}

/// One record of macro definitions of a document.
#[derive(Deserialize)]
struct Record {
    id: String,
    #[serde(default)]
    definitions: Vec<Definition>,
}

/// One definition of a record.
#[derive(Deserialize)]
struct Definition {
    command: String,
    name: String,
    /// What the definition defines: `macro`, `environment` or `alias`
    /// with a body; `theorem`, `symbol`, `alphabet` or `incomplete`.
    form: String,
    #[serde(default)]
    args: u8,
    default: Option<String>,
    /// The body; none for a form without one.
    body: Option<String>,
    /// The parameter text of a `\def`, such as `#1` or `[#1]`.
    parameters: Option<String>,
}

impl Definition {
    fn body(&self) -> &str {
        self.body.as_deref().unwrap_or_default()
    }

    /// The parameter text of a `\def`: as the record gives it, or `#1`
    /// to `#args`.
    fn parameters(&self) -> String {
        self.parameters.clone().unwrap_or_else(|| params(self.args))
    }

    /// The definition as LaTeX, as a preamble holds it; none for a form
    /// of definition that a formula cannot use.
    fn latex(&self) -> Option<String> {
        if !matches!(self.form.as_str(), "macro" | "alias") {
            return None;
        }
        let name = &self.name;
        let body = self.body();
        let args = self.args;
        Some(match self.command.trim_end_matches('*') {
            "newcommand" | "renewcommand" | "providecommand" | "DeclareRobustCommand" => {
                let arguments = match (args, &self.default) {
                    (0, _) => String::new(),
                    (_, Some(default)) => format!("[{args}][{default}]"),
                    (_, None) => format!("[{args}]"),
                };
                format!("\\{}{{{name}}}{arguments}{{{body}}}", self.command)
            }
            "def" | "gdef" | "edef" | "xdef" => {
                format!("\\{}{name}{}{{{body}}}", self.command, self.parameters())
            }
            "let" => format!("\\let{name}{body}"),
            "DeclareMathOperator" => format!("\\{}{{{name}}}{{{body}}}", self.command),
            _ => return None,
        })
    }

    /// The definition as the renderers take it.
    fn for_renderers(&self) -> Option<String> {
        let name = &self.name;
        let body = self.body();
        Some(match self.command.as_str() {
            "DeclareMathOperator" => format!("\\def{name}{{\\operatorname{{{body}}}}}"),
            "DeclareMathOperator*" => format!("\\def{name}{{\\operatorname*{{{body}}}}}"),
            _ if self.default.is_some() => self.latex()?,
            "let" => format!("\\let{name}{body}"),
            _ => {
                self.latex()?;
                format!("\\def{name}{}{{{body}}}", self.parameters())
            }
        })
    }
}

/// The parameters `#1` to `#args` of a `\def`.
fn params(args: u8) -> String {
    (1..=args.min(9))
        .flat_map(|n| ['#', char::from(b'0' + n)])
        .collect()
}

/// Reads the records of the `.contexts.jsonl` files of a corpus.
pub fn read_contexts(files: &[PathBuf]) -> Result<Contexts, Error> {
    let mut contexts = Contexts::new();
    for path in files {
        for line in open(path)?.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let record: Record = serde_json::from_str(&line)
                .map_err(|e| format!("{}: not a context record: {e}", path.display()))?;
            let preamble: Vec<String> = record
                .definitions
                .iter()
                .filter_map(Definition::latex)
                .collect();
            let definitions = record
                .definitions
                .iter()
                .filter_map(|definition| {
                    Some((
                        definition.name.clone(),
                        definition.for_renderers()?,
                        definition.body().to_owned(),
                    ))
                })
                .collect();
            contexts.insert(
                record.id,
                Rc::new(Document {
                    preamble: preamble.join("\n").into(),
                    definitions,
                }),
            );
        }
    }
    Ok(contexts)
}
