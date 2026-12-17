//! Tables: `Table` nodes.

use super::{Latex, label_text};
use crate::tree::{Align, Column, Kind, Line, NodeId, TableRole, TableRow};
use crate::write::Writer;

/// The environment that writes a table.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Environment {
    Matrix,
    Aligned,
    Gathered,
    /// The display environments that take a `\tag*` in each line: `align*`
    /// for the lines of `aligned`, `gather*` for those of `gathered`.
    Align,
    Gather,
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
            Environment::Align => "align*",
            Environment::Gather => "gather*",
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
/// `\\`, and a line between rows after the row separator. A labelled
/// table of one line is written as the line followed by its label.
pub(super) fn table(w: &mut Writer<'_, Latex>, id: NodeId, role: TableRole, layout: u32) {
    if let Some(row) = labelled_line(w, id) {
        let tagged = w.whole_display == Some(id);
        for cell in row.cells {
            w.node(cell);
        }
        label(w, row.label, tagged);
        return;
    }
    write(w, id, role, layout, Surround::Nothing);
}

/// The one row of a labelled table of one line: a table of one cell, or
/// a row of equations. A row of equations with display content in more
/// than one cell keeps its environment, which keeps the display style,
/// unless the table is the whole of a display formula.
fn labelled_line<'a>(w: &Writer<'a, Latex>, id: NodeId) -> Option<TableRow<'a>> {
    let Kind::Table { role, .. } = w.tree.kind(id) else {
        return None;
    };
    let mut rows = w.tree.rows(id);
    let row = rows.next()?;
    if row.label.is_none() || rows.next().is_some() {
        return None;
    }
    let mut cells = row.cells.clone();
    let line = cells.nth(1).is_none()
        || role == TableRole::Equations
            && (w.whole_display == Some(id) || !row.cells.clone().any(|cell| w.tree.is_tall(cell)));
    line.then_some(row)
}

/// Writes the label of a row at its end, unless it shows nothing: as `\tag*`
/// where the line takes a tag, and otherwise as the label itself after a
/// `\qquad`.
pub(super) fn label(w: &mut Writer<'_, Latex>, label: Option<NodeId>, tagged: bool) {
    let Some(label) = label.filter(|&label| !w.tree.shows_nothing(label, w.texts)) else {
        return;
    };
    if tagged {
        w.ask_space();
        w.command("\\tag*");
        w.open_group();
        label_text(w, label);
        w.close_group();
    } else {
        // Written as the space `\qquad` that reading it gives.
        w.command("\\qquad");
        w.node(label);
    }
}

/// Writes the table `id`, which is the whole content of a fence, as an
/// environment that includes the fence, and returns whether it did. The
/// fence is written around any other table.
pub(super) fn fenced(w: &mut Writer<'_, Latex>, id: NodeId, surround: Surround) -> bool {
    let Kind::Table { role, layout, .. } = w.tree.kind(id) else {
        return false;
    };
    if labelled_line(w, id).is_some() {
        return false;
    }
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
    let environment = match environment(role, columns, row_lines, surround) {
        // Labelled lines that are the whole of a display formula are
        // written in the display environment, which numbers them.
        Environment::Aligned if w.whole_display == Some(id) && is_labelled(w, id) => {
            Environment::Align
        }
        Environment::Gathered if w.whole_display == Some(id) && is_labelled(w, id) => {
            Environment::Gather
        }
        environment => environment,
    };
    let tagged = matches!(environment, Environment::Align | Environment::Gather);
    // LaTeX sets the cells of every environment but the equation ones
    // in text style.
    let text_style = !matches!(
        environment,
        Environment::Aligned | Environment::Align | Environment::Gathered | Environment::Gather
    );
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
    w.row_start();
    // Lines that align left stand behind an empty left-hand side.
    let ahead = matches!(environment, Environment::Aligned | Environment::Align)
        && columns.first().is_some_and(|c| c.align == Align::Left)
        && width == 1;
    w.cells(id, text_style, |w| rows(w, id, row_lines, ahead, tagged));
    w.cancel_space();
    w.out.push_str("\\end");
    w.open_group();
    w.out.push_str(environment.name());
    w.close_group();
}

/// Writes the rows of the table `id`, with the lines between them, each
/// row's cells and its label; with `ahead`, each line behind an empty
/// left-hand side.
fn rows(w: &mut Writer<'_, Latex>, id: NodeId, row_lines: &[Line], ahead: bool, tagged: bool) {
    // A row break before `\end` starts no row, so the rows of one empty
    // cell at the end are left out.
    let kept = if ahead {
        usize::MAX
    } else {
        w.tree
            .rows(id)
            .enumerate()
            .filter(|(index, row)| {
                *index == 0 || !is_blank(w, row.clone(), row_lines.get(index - 1))
            })
            .last()
            .map_or(0, |(index, _)| index + 1)
    };
    for (index, row) in w.tree.rows(id).enumerate().take(kept) {
        if index > 0 {
            w.ask_space();
            w.command("\\\\");
            if !ahead {
                w.row_start();
                match row_lines.get(index - 1) {
                    Some(Line::Solid) => w.command("\\hline"),
                    Some(Line::Dashed) => w.command("\\hdashline"),
                    _ => {}
                }
            }
        }
        if ahead {
            w.ask_space();
            w.char('&');
        }
        for (column, cell) in row.cells.enumerate() {
            if column > 0 {
                w.ask_space();
                w.char('&');
            }
            if index > 0 || column > 0 || ahead {
                w.ask_space();
            }
            w.node(cell);
        }
        label(w, row.label, tagged);
    }
}

/// Whether `row`, a row of a table after its first, holds one empty cell
/// and no label, with no line above it.
fn is_blank(w: &Writer<'_, Latex>, row: TableRow<'_>, line_above: Option<&Line>) -> bool {
    let mut cells = row.cells;
    let line_above = line_above.is_some_and(|&line| line != Line::None);
    row.label
        .is_none_or(|label| w.tree.shows_nothing(label, w.texts))
        && !line_above
        && cells
            .next()
            .is_some_and(|cell| w.tree.is_empty(cell) || w.is_blank(cell))
        && cells.next().is_none()
}

/// Whether the table `id` has labelled rows.
fn is_labelled(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    matches!(w.tree.kind(id), Kind::Table { labelled: true, .. })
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
