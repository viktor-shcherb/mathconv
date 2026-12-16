//! `cargo xtask formats`: writes what the documentation and the npm
//! package say about the formats from the engine's declaration of them:
//! the formats sentence, the format matrix and the table of options of the
//! options guide, and
//! the format, option and fallback types of the TypeScript declarations.
//! With `--check` it fails when a file differs; `cargo xtask check` runs it
//! so.

use std::fmt::Write as _;
use std::fs;

use mathconv::{FORMATS, FallbackCode, FormatInfo, OptionInfo, Role, Values};

use crate::{Error, replace_marked, root};

/// The options guide and its marked sections.
const GUIDE: &str = "docs/guide/04-options.md";
/// The TypeScript declarations of the npm package.
const DECLARATIONS: &str = "crates/mathconv-wasm/npm/index.d.ts";

pub fn run(check: bool) -> Result<(), Error> {
    let mut stale = Vec::new();
    for (path, sections) in [
        (
            GUIDE,
            vec![
                ("<!-- formats:start -->", "<!-- formats:end -->", sentence()),
                ("<!-- matrix:start -->\n", "<!-- matrix:end -->", matrix()?),
                ("<!-- options:start -->\n", "<!-- options:end -->", table()),
            ],
        ),
        (
            DECLARATIONS,
            vec![("// formats:start\n", "// formats:end", declarations())],
        ),
    ] {
        let file = root().join(path);
        let text = fs::read_to_string(&file)?;
        let mut updated = text.clone();
        for (start, end, content) in sections {
            updated = replace_marked(&updated, start, end, &content)
                .map_err(|error| format!("{path}: {error}"))?;
        }
        if updated == text {
            continue;
        }
        if check {
            stale.push(path);
        } else {
            fs::write(&file, updated)?;
        }
    }
    if stale.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} differ from the formats of the engine; run `cargo xtask formats`",
            stale.join(" and ")
        )
        .into())
    }
}

fn of_role(role: Role) -> impl Iterator<Item = &'static FormatInfo> {
    FORMATS.iter().filter(move |format| format.role == role)
}

/// The names, in backticks, joined as a list in a sentence.
fn listed<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<String> = names.map(|name| format!("`{name}`")).collect();
    match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// The names, in backticks, separated by commas, as a table cell lists
/// them.
fn listed_with_commas<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The default format of a role: the first one declared.
fn default(role: Role) -> &'static str {
    of_role(role).next().map_or("", |format| format.name)
}

/// The sentences of the guide that name the formats and the defaults.
fn sentence() -> String {
    let part = |role: Role| {
        let count = of_role(role).count();
        let names = listed(of_role(role).map(|format| format.name));
        if count == 1 {
            format!("{} format is {names}", role.name())
        } else {
            format!("{} formats are {names}", role.name())
        }
    };
    format!(
        "The {}, and the {}. The defaults are `{}` and `{}`.",
        part(Role::Source),
        part(Role::Target),
        default(Role::Source),
        default(Role::Target)
    )
}

/// The guide page of each format: what a reader takes, or the rules of
/// what a writer writes.
const FORMAT_PAGES: [(Role, &str, &str); 6] = [
    (Role::Source, "mathml", "06-supported-mathml.md"),
    (Role::Source, "latex", "07-supported-latex.md"),
    (Role::Source, "text", "08-supported-text.md"),
    (Role::Target, "latex", "12-latex-style.md"),
    (Role::Target, "text", "13-text-output.md"),
    (Role::Target, "mathml", "14-mathml-output.md"),
];

/// A format's name in backticks, linked to its guide page.
fn linked(format: &FormatInfo) -> Result<String, Error> {
    FORMAT_PAGES
        .iter()
        .find(|(role, name, _)| *role == format.role && *name == format.name)
        .map(|(_, name, page)| format!("[`{name}`]({page})"))
        .ok_or_else(|| {
            format!(
                "the {} format `{}` has no guide page in FORMAT_PAGES",
                format.role.name(),
                format.name
            )
            .into()
        })
}

/// The format matrix of the guide: a row for each source, a column for
/// each target, and in each cell whether the converter of the pair
/// exists. The headings link to the guide pages of the formats.
fn matrix() -> Result<String, Error> {
    let mut table = String::from("| From \\ to |");
    for target in of_role(Role::Target) {
        write!(table, " {} |", linked(target)?)?;
    }
    table.push_str("\n|---|");
    for _ in of_role(Role::Target) {
        table.push_str("---|");
    }
    table.push('\n');
    for source in of_role(Role::Source) {
        write!(table, "| {} |", linked(source)?)?;
        for target in of_role(Role::Target) {
            let built = mathconv::Converter::from_names(source.name, target.name, []).is_ok();
            table.push_str(if built { " yes |" } else { " no |" });
        }
        table.push('\n');
    }
    Ok(table)
}

/// The targets that take carried TeX, which an option that needs it
/// names.
fn carried_tex_targets() -> String {
    listed(
        of_role(Role::Target)
            .filter(|format| format.takes_carried_tex)
            .map(|format| format.name),
    )
}

/// Every option with the formats it belongs to, in the order of the
/// declaration: formats that declare an option of the same name share it.
fn options() -> Vec<(Vec<&'static FormatInfo>, &'static OptionInfo)> {
    let mut options: Vec<(Vec<&'static FormatInfo>, &'static OptionInfo)> = Vec::new();
    for format in FORMATS {
        for option in format.options {
            match options
                .iter_mut()
                .find(|(_, known)| known.name == option.name)
            {
                Some((formats, _)) => formats.push(format),
                None => options.push((vec![format], option)),
            }
        }
    }
    options
}

/// The table of options of the guide, in Python's spelling, sorted by
/// option.
fn table() -> String {
    let mut rows = vec![[
        "Option".to_owned(),
        "Belongs to".to_owned(),
        "Values".to_owned(),
        "Default".to_owned(),
    ]];
    let mut options = options();
    options.sort_by_key(|(_, option)| option.name);
    for (formats, option) in options {
        let mut belongs = listed_with_commas(formats.iter().map(|format| format.name));
        if option.needs_carried_tex {
            write!(belongs, ", with target {}", carried_tex_targets()).ok();
        }
        let python = |value: &str| match option.values {
            Values::Bool if value == "true" => "`True`".to_owned(),
            Values::Bool => "`False`".to_owned(),
            Values::Choice(_) | Values::Text => format!("`\"{value}\"`"),
        };
        let values = match option.values {
            Values::Bool => "`True`, `False`".to_owned(),
            Values::Text => "any `str`".to_owned(),
            Values::Choice(names) => names
                .iter()
                .map(|name| python(name))
                .collect::<Vec<_>>()
                .join(", "),
        };
        rows.push([
            format!("`{}`", option.name),
            belongs,
            values,
            python(option.default),
        ]);
    }
    let widths: Vec<usize> = (0..4)
        .map(|column| {
            rows.iter()
                .map(|row| row[column].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut table = String::new();
    for (index, row) in rows.iter().enumerate() {
        let cells: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!(" {cell:width$} "))
            .collect();
        writeln!(table, "|{}|", cells.join("|")).ok();
        if index == 0 {
            let rules: Vec<String> = widths.iter().map(|width| "-".repeat(width + 2)).collect();
            writeln!(table, "|{}|", rules.join("|")).ok();
        }
    }
    table
}

/// The TypeScript types of the formats, the options and the fallback
/// codes.
fn declarations() -> String {
    let union = |names: Vec<String>| names.join(" | ");
    let quoted = |role| {
        union(
            of_role(role)
                .map(|format| format!("\"{}\"", format.name))
                .collect(),
        )
    };
    let mut out = format!(
        "/** The source formats. */\nexport type Source = {};\n\n\
         /** The target formats. */\nexport type Target = {};\n\n\
         /** The formats of a conversion and the options of the engine. */\n\
         export interface Options {{\n  \
         /** The source format; `{}` by default. */\n  source?: Source;\n  \
         /** The target format; `{}` by default. */\n  target?: Target;\n",
        quoted(Role::Source),
        quoted(Role::Target),
        default(Role::Source),
        default(Role::Target),
    );
    for (formats, option) in options() {
        let mut comment = option.summary.to_owned();
        if let Values::Choice(_) = option.values {
            write!(comment, "; `{}` by default", option.default).ok();
        }
        let role = formats.first().map_or(Role::Source, |format| format.role);
        if option.needs_carried_tex {
            write!(comment, "; target {} only", carried_tex_targets()).ok();
        } else if of_role(role).count() > formats.len() {
            write!(
                comment,
                "; {} {} only",
                role.name(),
                listed(formats.iter().map(|format| format.name))
            )
            .ok();
        }
        let kind = match option.values {
            Values::Bool => "boolean".to_owned(),
            Values::Text => "string".to_owned(),
            Values::Choice(names) => {
                union(names.iter().map(|name| format!("\"{name}\"")).collect())
            }
        };
        write!(out, "  /** {comment}. */\n  {}?: {kind};\n", option.name).ok();
    }
    out.push_str("}\n\n/** The codes of the fallbacks. */\nexport type FallbackCode =\n");
    let codes: Vec<String> = FallbackCode::ALL
        .iter()
        .map(|code| format!("  | \"{}\"", code.name()))
        .collect();
    out.push_str(&codes.join("\n"));
    out.push_str(";\n");
    out
}
