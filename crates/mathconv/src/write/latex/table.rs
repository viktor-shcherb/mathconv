//! Tables: `Table` nodes.

use super::Latex;
use crate::tree::{Align, Column, Line, NodeId, TableRole};
use crate::write::Writer;

/// The environment that writes a table.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Environment {
    Matrix,
    Aligned,
    Gathered,
    Array,
}

impl Environment {
    fn name(self) -> &'static str {
        match self {
            Environment::Matrix => "matrix",
            Environment::Aligned => "aligned",
            Environment::Gathered => "gathered",
            Environment::Array => "array",
        }
    }
}

/// Writes a table as an environment: cells separated by `&`, rows by
/// `\\`, and a line between rows after the row separator.
pub(super) fn table(w: &mut Writer<'_, Latex>, id: NodeId, role: TableRole, layout: u32) {
    let columns = w.tree.columns(layout);
    let row_lines = w.tree.row_lines(layout);
    let width = columns.len();
    if width == 0 {
        return;
    }
    let environment = environment(role, columns, row_lines);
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
    for (index, cell) in w.tree.children(id).enumerate() {
        if index > 0 {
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

/// The first environment that fits: `aligned` for equations whose
/// columns alternate right and left, `gathered` for one centred column
/// of equations, `matrix` for a centred matrix, each without lines, and
/// `array` for any other table.
fn environment(role: TableRole, columns: &[Column], row_lines: &[Line]) -> Environment {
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
    match role {
        _ if lines => Environment::Array,
        TableRole::Equations if alternates => Environment::Aligned,
        TableRole::Equations if columns.len() == 1 && centred => Environment::Gathered,
        TableRole::Matrix if centred => Environment::Matrix,
        _ => Environment::Array,
    }
}
