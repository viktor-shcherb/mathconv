//! The figures that the site states, read from the tree of its engine:
//! the coverage tables of the README between their marker comments, the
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
    /// The coverage tables: one for each target format, or one for all
    /// with a `To` column.
    tables: Vec<Table>,
    /// The paragraph under the tables, as Markdown.
    note: String,
    pub throughput: Throughput,
    /// The install command.
    pub install: String,
    /// The Python examples of the README's usage section.
    pub usage: Vec<String>,
}

/// One coverage table of the README.
#[derive(Debug, PartialEq, Eq)]
struct Table {
    /// The heading above the table, such as `LaTeX output`, which names
    /// the target of its rows; none for a table with a `To` column.
    heading: Option<String>,
    header: Vec<String>,
    rows: Vec<Vec<String>>,
    /// Whether each column is aligned to the right.
    right: Vec<bool>,
}

impl Table {
    fn column(&self, name: &str) -> Option<usize> {
        self.header.iter().position(|cell| cell == name)
    }

    /// The target format of a row: the table's, or its `To` cell.
    fn target(&self, row: &[String]) -> String {
        match (&self.heading, self.column("To")) {
            (_, Some(to)) => row.get(to).cloned().unwrap_or_default(),
            (Some(heading), None) => heading
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_lowercase(),
            (None, None) => String::new(),
        }
    }

    fn source(&self, row: &[String]) -> String {
        self.column("From")
            .and_then(|from| row.get(from))
            .cloned()
            .unwrap_or_default()
    }
}

/// Columns of a coverage table that are not a measure of coverage.
const NOT_MEASURES: [&str; 4] = ["From", "To", "Formulas", "Formulas a second"];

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
        let (tables, note) = coverage_parts(block);
        if tables.iter().all(|table| table.rows.is_empty()) {
            return Err("the coverage tables of the README have no rows".into());
        }
        let figures = Figures {
            tables,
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
    /// the coverage tables.
    pub fn conversions(&self) -> Result<Vec<(String, String)>, Error> {
        let mut conversions = Vec::new();
        for table in &self.tables {
            if table.column("From").is_none() {
                return Err("a coverage table has no column `From`".into());
            }
            for row in &table.rows {
                conversions.push((table.source(row), table.target(row)));
            }
        }
        Ok(conversions)
    }

    /// The table and the row of a conversion.
    fn row(&self, source: &str, target: &str) -> Result<(&Table, &[String]), Error> {
        self.tables
            .iter()
            .find_map(|table| {
                table
                    .rows
                    .iter()
                    .find(|row| table.source(row) == source && table.target(row) == target)
                    .map(|row| (table, row.as_slice()))
            })
            .ok_or_else(|| format!("the coverage tables have no row {source} to {target}").into())
    }

    /// The columns of the coverage table of a conversion that hold a
    /// measure of its coverage.
    pub fn measure_columns(&self, source: &str, target: &str) -> Result<Vec<&str>, Error> {
        let (table, _) = self.row(source, target)?;
        Ok(table
            .header
            .iter()
            .map(String::as_str)
            .filter(|name| !NOT_MEASURES.contains(name))
            .collect())
    }

    /// A cell of the coverage table of a conversion.
    pub fn cell(&self, source: &str, target: &str, column: &str) -> Result<&str, Error> {
        let (table, row) = self.row(source, target)?;
        table
            .column(column)
            .and_then(|index| row.get(index))
            .map(String::as_str)
            .ok_or_else(|| {
                format!("the coverage table of {source} to {target} has no column `{column}`")
                    .into()
            })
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

    /// The coverage tables as HTML, each under its heading.
    pub fn coverage_table(&self) -> String {
        let mut html = String::new();
        for table in &self.tables {
            let class = |column: usize| {
                if table.right.get(column).copied().unwrap_or(true) {
                    ""
                } else {
                    " class=\"l\""
                }
            };
            if let Some(heading) = &table.heading {
                let _ = writeln!(html, "<h3>{}</h3>", escape(heading));
            }
            html.push_str("<div class=\"table-wrap\"><table class=\"figures\">\n<thead><tr>");
            for (column, cell) in table.header.iter().enumerate() {
                let _ = write!(
                    html,
                    "<th{} scope=\"col\">{}</th>",
                    class(column),
                    escape(cell)
                );
            }
            html.push_str("</tr></thead>\n<tbody>\n");
            for row in &table.rows {
                html.push_str("<tr>");
                for (column, cell) in row.iter().enumerate() {
                    let _ = write!(html, "<td{}>{}</td>", class(column), escape(cell));
                }
                html.push_str("</tr>\n");
            }
            html.push_str("</tbody></table></div>\n");
        }
        html
    }

    /// The note under the coverage tables, as HTML: a paragraph for each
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

/// The coverage tables, each with the heading above it, and the
/// paragraph under them.
fn coverage_parts(block: &str) -> (Vec<Table>, String) {
    let mut tables: Vec<Table> = Vec::new();
    let mut heading = None;
    let mut in_table = false;
    let mut paragraph = Vec::new();
    for line in block.lines() {
        if line.starts_with('|') {
            let row = cells(line);
            if !in_table {
                tables.push(Table {
                    heading: heading.take(),
                    header: row,
                    rows: Vec::new(),
                    right: Vec::new(),
                });
                in_table = true;
            } else if let Some(table) = tables.last_mut() {
                if row.iter().all(|cell| cell.starts_with("---")) {
                    table.right = row.iter().map(|cell| cell.ends_with(':')).collect();
                } else {
                    table.rows.push(row);
                }
            }
            continue;
        }
        in_table = false;
        if let Some(title) = line.strip_prefix("### ") {
            heading = Some(title.trim().to_owned());
        } else if !line.trim().is_empty() {
            paragraph.push(line.trim());
        }
    }
    (tables, paragraph.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_rows_and_alignment_are_read() {
        let block =
            "| From | To | N |\n| --- | --- | ---: |\n| mathml | latex | 5 |\n\nNote *x*.\n";
        let (tables, note) = coverage_parts(block);
        assert_eq!(
            tables,
            vec![Table {
                heading: None,
                header: vec!["From".into(), "To".into(), "N".into()],
                rows: vec![vec!["mathml".into(), "latex".into(), "5".into()]],
                right: vec![false, false, true],
            }]
        );
        assert_eq!(tables[0].target(&tables[0].rows[0]), "latex");
        assert_eq!(note, "Note *x*.");
    }

    #[test]
    fn a_table_under_a_heading_converts_to_its_format() {
        let block = "### LaTeX output\n\n| From | N |\n| --- | ---: |\n| mathml | 5 |\n\n\
                     ### Text output\n\n| From | N |\n| --- | ---: |\n| latex | 6 |\n\nNote.\n";
        let (tables, note) = coverage_parts(block);
        let conversions: Vec<(String, String)> = tables
            .iter()
            .flat_map(|t| t.rows.iter().map(|r| (t.source(r), t.target(r))))
            .collect();
        assert_eq!(
            conversions,
            [
                ("mathml".into(), "latex".into()),
                ("latex".into(), "text".into())
            ]
        );
        assert_eq!(note, "Note.");
    }

    #[test]
    fn readme_sections_give_the_install_line_and_examples() {
        let readme = "# x\n\n## Installation\n\n```sh\npip install x\n```\n\n## Usage\n\n\
                      ```python\na = 1\n```\n\ntext\n\n```python\nb = 2\n```\n";
        assert_eq!(install_line(readme).unwrap(), "pip install x");
        assert_eq!(code_blocks(readme, "Usage", "python"), ["a = 1", "b = 2"]);
    }
}
