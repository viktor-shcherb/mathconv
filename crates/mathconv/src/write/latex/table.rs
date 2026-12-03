//! Tables: `Table` nodes.

use super::Latex;
use crate::tree::{Align, Column, Kind, Line, NodeId, TableRole};
use crate::write::Writer;

/// The environment that writes a table.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Environment {
    Matrix,
    Aligned,
    Gathered,
    Array,
    Cases,
    /// A matrix whose fence the environment writes: `pmatrix`,
    /// `bmatrix`, `Bmatrix`, `vmatrix` or `Vmatrix`.
    Fenced(&'static str),
}

impl Environment {
    fn name(self) -> &'static str {
        match self {
            Environment::Matrix => "matrix",
            Environment::Aligned => "aligned",
            Environment::Gathered => "gathered",
            Environment::Array => "array",
            Environment::Cases => "cases",
            Environment::Fenced(name) => name,
        }
    }

    /// Whether the environment draws what surrounds the table.
    fn absorbs_surround(self) -> bool {
        matches!(self, Environment::Cases | Environment::Fenced(_))
    }
}

/// What stands directly around a table, which can be part of its
/// environment.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Surround {
    Nothing,
    /// A `{` with no closing partner.
    Brace,
    /// A fence that stretches, by its delimiters.
    Round,
    Square,
    Braces,
    Bars,
    DoubleBars,
}

impl Surround {
    /// The surround that a fence with these delimiters gives its table.
    pub(super) fn of_fence(open: &str, close: &str, stretchy: bool) -> Self {
        match (open, close) {
            ("{", "") => Surround::Brace,
            _ if !stretchy => Surround::Nothing,
            ("(", ")") => Surround::Round,
            ("[", "]") => Surround::Square,
            ("{", "}") => Surround::Braces,
            ("|", "|") => Surround::Bars,
            ("\u{2016}", "\u{2016}") => Surround::DoubleBars,
            _ => Surround::Nothing,
        }
    }

    fn matrix(self) -> Option<&'static str> {
        match self {
            Surround::Round => Some("pmatrix"),
            Surround::Square => Some("bmatrix"),
            Surround::Braces => Some("Bmatrix"),
            Surround::Bars => Some("vmatrix"),
            Surround::DoubleBars => Some("Vmatrix"),
            Surround::Nothing | Surround::Brace => None,
        }
    }
}

/// Writes a table as an environment: cells separated by `&`, rows by
/// `\\`, and a line between rows after the row separator.
pub(super) fn table(w: &mut Writer<'_, Latex>, id: NodeId, role: TableRole, layout: u32) {
    let surround = if w.follows_cases_brace(id) {
        Surround::Brace
    } else {
        Surround::Nothing
    };
    write(w, id, role, layout, surround);
}

/// Writes the table `id`, which is the whole content of a fence, as an
/// environment that includes the fence, and returns whether it did. The
/// fence is written around any other table.
pub(super) fn fenced(w: &mut Writer<'_, Latex>, id: NodeId, surround: Surround) -> bool {
    let Kind::Table { role, layout } = w.tree.kind(id) else {
        return false;
    };
    let environment = environment(
        role,
        w.tree.columns(layout),
        w.tree.row_lines(layout),
        surround,
    );
    if !environment.absorbs_surround() {
        return false;
    }
    write(w, id, role, layout, surround);
    true
}

fn write(w: &mut Writer<'_, Latex>, id: NodeId, role: TableRole, layout: u32, surround: Surround) {
    let columns = w.tree.columns(layout);
    let row_lines = w.tree.row_lines(layout);
    let width = columns.len();
    if width == 0 {
        return;
    }
    let environment = environment(role, columns, row_lines, surround);
    w.command("\\begin");
    w.open_group();
    w.out.push_str(environment.name());
    w.close_group();
    if environment == Environment::Array {
        w.open_group();
        for (index, column) in columns.iter().enumerate() {
            w.out.push(match column.align {
                Align::Left => 'l',
                Align::Center => 'c',
                Align::Right => 'r',
            });
            if index + 1 < width {
                match column.line_after {
                    Line::None => {}
                    Line::Solid => w.out.push('|'),
                    Line::Dashed => w.out.push(':'),
                }
            }
        }
        w.close_group();
    }
    // Lines that align left stand behind an empty left-hand side.
    let ahead = environment == Environment::Aligned
        && columns.first().is_some_and(|c| c.align == Align::Left)
        && width == 1;
    for (index, cell) in w.tree.children(id).enumerate() {
        if ahead {
            if index > 0 {
                w.ask_space();
                w.command("\\\\");
            }
            w.ask_space();
            w.char('&');
            w.ask_space();
        } else if index > 0 {
            w.ask_space();
            if index % width == 0 {
                w.command("\\\\");
                match row_lines.get(index / width - 1) {
                    Some(Line::Solid) => w.command("\\hline"),
                    Some(Line::Dashed) => w.command("\\hdashline"),
                    _ => {}
                }
            } else {
                w.char('&');
            }
            w.ask_space();
        }
        w.node(cell);
    }
    w.cancel_space();
    w.out.push_str("\\end");
    w.open_group();
    w.out.push_str(environment.name());
    w.close_group();
}

/// The first environment that fits: `cases` for a table of at most two
/// columns after a `{` without partner, `aligned` for equations whose
/// columns alternate right and left or that is one column aligned right
/// or left, `pmatrix` and its kin for a
/// centred table inside a fence of the matching brackets, `gathered`
/// for one centred column of equations, `matrix` for a centred matrix,
/// each without lines, and `array` for any other table.
fn environment(
    role: TableRole,
    columns: &[Column],
    row_lines: &[Line],
    surround: Surround,
) -> Environment {
    let lines = columns.iter().any(|c| c.line_after != Line::None)
        || row_lines.iter().any(|&line| line != Line::None);
    let centred = columns.iter().all(|c| c.align == Align::Center);
    let alternates = columns.len() >= 2
        && columns.iter().enumerate().all(|(index, c)| {
            c.align
                == if index % 2 == 0 {
                    Align::Right
                } else {
                    Align::Left
                }
        });
    let single = columns.len() == 1 && columns.iter().all(|c| c.align != Align::Center);
    match role {
        _ if lines => Environment::Array,
        _ if surround == Surround::Brace && columns.len() <= 2 => Environment::Cases,
        TableRole::Equations if alternates || single => Environment::Aligned,
        _ if centred && surround.matrix().is_some() => {
            Environment::Fenced(surround.matrix().unwrap_or("matrix"))
        }
        TableRole::Equations if columns.len() == 1 && centred => Environment::Gathered,
        TableRole::Matrix if centred => Environment::Matrix,
        _ => Environment::Array,
    }
}
