//! The figures that the site states, read from the tree of its engine:
//! the coverage table of the README between its marker comments, the
//! speed measured in `bench/throughput.json`, and the install line and
//! Python examples of the README. `cargo xtask check` keeps all of them
//! current in every commit, so the tree of a release describes that
//! release.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::Error;
use crate::bench::grouped;
use crate::throughput::{self, Throughput};

use super::markdown;
use super::template::escape;

const README: &str = "README.md";
const COVERAGE_START: &str = "<!-- coverage:start -->";
const COVERAGE_END: &str = "<!-- coverage:end -->";

pub struct Figures {
    /// The header of the coverage table and its body rows.
    header: Vec<String>,
    rows: Vec<Vec<String>>,
    /// Whether each column is aligned to the right.
    right: Vec<bool>,
    /// The paragraph under the table, as Markdown.
    note: String,
    pub throughput: Throughput,
    /// The install command.
    pub install: String,
    /// The Python examples of the README's usage section.
    pub usage: Vec<String>,
}

/// The rates of one pair of formats, in formulas a second.
pub struct Speed {
    pub typical_batch: f64,
    pub typical_core: f64,
    pub whole_batch: f64,
    pub whole_core: f64,
}

impl Figures {
    pub fn read(tree: &Path) -> Result<Figures, Error> {
        let readme = fs::read_to_string(tree.join(README))?;
        let block = between(&readme, COVERAGE_START, COVERAGE_END)?;
        let (mut rows, right, note) = coverage_parts(block);
        if rows.len() < 2 {
            return Err("the coverage table of the README has no rows".into());
        }
        let header = rows.remove(0);
        let figures = Figures {
            header,
            rows,
            right,
            note,
            throughput: throughput::read(tree)?,
            install: install_line(&readme)?,
            usage: code_blocks(&readme, "Usage", "python")
                .into_iter()
                .map(str::to_owned)
                .collect(),
        };
        if figures.usage.is_empty() {
            return Err("the README has no Python examples under Usage".into());
        }
        for (source, target) in figures.conversions()? {
            figures.speed(&source, &target)?;
        }
        Ok(figures)
    }

    /// The conversions measured, as pairs of format names, in the order of
    /// the coverage table.
    pub fn conversions(&self) -> Result<Vec<(String, String)>, Error> {
        let from = self.column("From")?;
        let to = self.column("To")?;
        Ok(self
            .rows
            .iter()
            .map(|row| {
                (
                    row.get(from).cloned().unwrap_or_default(),
                    row.get(to).cloned().unwrap_or_default(),
                )
            })
            .collect())
    }

    fn column(&self, name: &str) -> Result<usize, Error> {
        self.header
            .iter()
            .position(|cell| cell == name)
            .ok_or_else(|| format!("the coverage table has no column `{name}`").into())
    }

    /// The columns of the coverage table that hold a measure.
    pub fn measure_columns(&self) -> Vec<&str> {
        self.header
            .iter()
            .map(String::as_str)
            .filter(|name| !["From", "To", "Formulas"].contains(name))
            .collect()
    }

    /// A cell of the coverage table.
    pub fn cell(&self, source: &str, target: &str, column: &str) -> Result<&str, Error> {
        let index = self.column(column)?;
        let (from, to) = (self.column("From")?, self.column("To")?);
        self.rows
            .iter()
            .find(|row| {
                row.get(from).is_some_and(|c| c == source)
                    && row.get(to).is_some_and(|c| c == target)
            })
            .and_then(|row| row.get(index))
            .map(String::as_str)
            .ok_or_else(|| format!("the coverage table has no row {source} to {target}").into())
    }

    /// The speed of a pair of formats.
    pub fn speed(&self, source: &str, target: &str) -> Result<Speed, Error> {
        let pair = format!("{source}-{target}");
        let t = &self.throughput;
        Ok(Speed {
            typical_batch: throughput::typical_rate(t, "python", "convert_batch", &pair)?,
            typical_core: throughput::typical_rate(t, "rust", "convert", &pair)?,
            whole_batch: throughput::whole_set_rate(t, "python", "convert_batch", &pair)?,
            whole_core: throughput::whole_set_rate(t, "rust", "convert", &pair)?,
        })
    }

    /// The coverage table as HTML.
    pub fn coverage_table(&self) -> String {
        let class = |column: usize| {
            if self.right.get(column).copied().unwrap_or(true) {
                ""
            } else {
                " class=\"l\""
            }
        };
        let mut html =
            String::from("<div class=\"table-wrap\"><table class=\"figures\">\n<thead><tr>");
        for (column, cell) in self.header.iter().enumerate() {
            let _ = write!(
                html,
                "<th{} scope=\"col\">{}</th>",
                class(column),
                escape(cell)
            );
        }
        html.push_str("</tr></thead>\n<tbody>\n");
        for row in &self.rows {
            html.push_str("<tr>");
            for (column, cell) in row.iter().enumerate() {
                let _ = write!(html, "<td{}>{}</td>", class(column), escape(cell));
            }
            html.push_str("</tr>\n");
        }
        html.push_str("</tbody></table></div>\n");
        html
    }

    /// The note under the coverage table, as HTML.
    /// The note under the coverage table, as HTML: a paragraph for each
    /// sentence that defines a term, so that the note can be set in
    /// columns without breaking a definition.
    pub fn coverage_note(&self) -> Result<String, Error> {
        let html = markdown::inline(&self.note)?;
        Ok(format!(
            "<div class=\"note\"><p>{}</p></div>",
            html.split(". <em>")
                .collect::<Vec<_>>()
                .join(".</p><p><em>")
        ))
    }

    /// The speed of every conversion as an HTML table.
    pub fn speed_table(&self) -> Result<String, Error> {
        let conversions = self.conversions()?;
        let mut html = String::from(
            "<div class=\"table-wrap\"><table class=\"figures\">\n<thead><tr>\
             <th class=\"l\" scope=\"col\">Conversion</th>\
             <th scope=\"col\">Typical, <code>convert_batch</code></th>\
             <th scope=\"col\">Typical, Rust core</th>\
             <th scope=\"col\">Whole set, <code>convert_batch</code></th>\
             <th scope=\"col\">Whole set, Rust core</th></tr></thead>\n<tbody>\n",
        );
        for (source, target) in &conversions {
            let speed = self.speed(source, target)?;
            let _ = writeln!(
                html,
                "<tr><td class=\"l\">{} to {}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape(source),
                escape(target),
                grouped(speed.typical_batch),
                grouped(speed.typical_core),
                grouped(speed.whole_batch),
                grouped(speed.whole_core)
            );
        }
        html.push_str("</tbody></table></div>\n");
        Ok(html)
    }

    /// The rates of each file of the benchmark set as an HTML table.
    pub fn files_table(&self) -> Result<String, Error> {
        let t = &self.throughput;
        let conversions = self.conversions()?;
        let mut files: Vec<(&str, u32)> = Vec::new();
        for rate in &t.measures {
            if rate.file != "all" && !files.iter().any(|(file, _)| *file == rate.file) {
                files.push((&rate.file, rate.formulas));
            }
        }
        let mut html = String::from(
            "<div class=\"table-wrap\"><table class=\"figures\">\n<thead><tr>\
             <th class=\"l\" scope=\"col\">File</th><th scope=\"col\">Formulas</th>",
        );
        for (source, target) in &conversions {
            for call in ["Rust core", "<code>convert_batch</code>"] {
                let _ = write!(
                    html,
                    "<th scope=\"col\">{} to {}, {call}</th>",
                    escape(source),
                    escape(target)
                );
            }
        }
        html.push_str("</tr></thead>\n<tbody>\n");
        for (file, formulas) in files {
            let _ = write!(
                html,
                "<tr><td class=\"l\"><code>{}</code></td><td>{}</td>",
                escape(file),
                grouped(f64::from(formulas))
            );
            for (source, target) in &conversions {
                let pair = format!("{source}-{target}");
                for (engine, call) in [("rust", "convert"), ("python", "convert_batch")] {
                    let rate = t
                        .measures
                        .iter()
                        .find(|m| {
                            m.engine == engine && m.call == call && m.file == file && m.pair == pair
                        })
                        .map_or_else(|| "-".to_owned(), |m| grouped(m.median));
                    let _ = write!(html, "<td>{rate}</td>");
                }
            }
            html.push_str("</tr>\n");
        }
        html.push_str("</tbody></table></div>\n");
        Ok(html)
    }
}

/// The note under the speed table, as HTML: the terms of its columns.
pub fn speed_note() -> String {
    let typical: Vec<String> = throughput::TYPICAL
        .iter()
        .map(|(source, files, holds)| {
            let files: Vec<String> = files
                .iter()
                .map(|file| format!("<code>{file}</code>"))
                .collect();
            format!("for {source} input, {holds} in {}", files.join(", "))
        })
        .collect();
    format!(
        "<div class=\"note\"><p><em>Typical</em>: {}, of which real documents are almost \
         entirely made.</p><p><em>Whole set</em>: every file below of the source format, \
         including large tables and stress cases.</p></div>",
        typical.join("; ")
    )
}

/// The text between two marker comments.
fn between<'a>(text: &'a str, start: &str, end: &str) -> Result<&'a str, Error> {
    let from = text
        .find(start)
        .ok_or_else(|| format!("the README has no `{start}` marker"))?
        + start.len();
    let rest = text.get(from..).unwrap_or_default();
    let to = rest
        .find(end)
        .ok_or_else(|| format!("the README has no `{end}` marker"))?;
    Ok(rest.get(..to).unwrap_or_default().trim())
}

/// The fenced code blocks of `language` in the section under `heading`.
fn code_blocks<'a>(readme: &'a str, heading: &str, language: &str) -> Vec<&'a str> {
    let section = readme
        .split("\n## ")
        .find(|section| section.starts_with(heading))
        .unwrap_or_default();
    let fence = format!("```{language}\n");
    section
        .split(&fence)
        .skip(1)
        .filter_map(|block| block.split("\n```").next())
        .collect()
}

/// The install command of the README.
fn install_line(readme: &str) -> Result<String, Error> {
    code_blocks(readme, "Installation", "sh")
        .first()
        .and_then(|block| block.lines().next())
        .map(str::to_owned)
        .ok_or_else(|| "the README has no install command under Installation".into())
}

/// The cells of a Markdown table row.
fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

/// The rows of the coverage table, whether each column is aligned to the
/// right, and the paragraph under the table.
fn coverage_parts(block: &str) -> (Vec<Vec<String>>, Vec<bool>, String) {
    let mut rows = Vec::new();
    let mut right = Vec::new();
    let mut paragraph = Vec::new();
    for line in block.lines() {
        if line.starts_with('|') {
            let row = cells(line);
            if row.iter().all(|cell| cell.starts_with("---")) {
                right = row.iter().map(|cell| cell.ends_with(':')).collect();
            } else {
                rows.push(row);
            }
        } else if !line.trim().is_empty() {
            paragraph.push(line.trim());
        }
    }
    (rows, right, paragraph.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_rows_and_alignment_are_read() {
        let block =
            "| From | To | N |\n| --- | --- | ---: |\n| mathml | latex | 5 |\n\nNote *x*.\n";
        let (rows, right, note) = coverage_parts(block);
        assert_eq!(
            rows,
            vec![vec!["From", "To", "N"], vec!["mathml", "latex", "5"]]
        );
        assert_eq!(right, vec![false, false, true]);
        assert_eq!(note, "Note *x*.");
    }

    #[test]
    fn readme_sections_give_the_install_line_and_examples() {
        let readme = "# x\n\n## Installation\n\n```sh\npip install x\n```\n\n## Usage\n\n\
                      ```python\na = 1\n```\n\ntext\n\n```python\nb = 2\n```\n";
        assert_eq!(install_line(readme).unwrap(), "pip install x");
        assert_eq!(code_blocks(readme, "Usage", "python"), ["a = 1", "b = 2"]);
    }
}
