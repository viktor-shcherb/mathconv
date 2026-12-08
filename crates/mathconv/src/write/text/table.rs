//! Tables: `Table` nodes.

use super::Text;
use crate::tree::{Align, Kind, NodeId, TableRole};
use crate::write::Writer;

/// Writes a matrix in square brackets, cells separated by `, ` and rows
/// by `; `. The rows of a table of equations are separated by `; ` and
/// the cells of a row by a space.
pub(super) fn table(w: &mut Writer<'_, Text>, id: NodeId, role: TableRole, layout: u32) {
    let matrix = role == TableRole::Matrix;
    write(w, id, layout, matrix, matrix);
}

/// Writes the table `id`, the whole content of a fence, as a matrix
/// without brackets, which the fence's delimiters replace, and returns
/// whether it did. A table of the `cases` kind must fit `cases`. Only a
/// matrix or a table whose columns are all centred is a matrix; any
/// other table is written by the usual rules inside the fence.
pub(super) fn fenced(w: &mut Writer<'_, Text>, id: NodeId, cases: bool) -> bool {
    let Kind::Table { role, layout, .. } = w.tree.kind(id) else {
        return false;
    };
    let centred = w
        .tree
        .columns(layout)
        .iter()
        .all(|column| column.align == Align::Center);
    let fits = if cases {
        w.is_cases_layout(layout)
    } else {
        role == TableRole::Matrix || centred
    };
    if fits {
        write(w, id, layout, true, false);
    }
    fits
}

/// Writes the cells of a table row by row, each row followed by its
/// label. With `commas` the cells of a row are separated by commas, and
/// with `brackets` the table is in square brackets.
fn write(w: &mut Writer<'_, Text>, id: NodeId, layout: u32, commas: bool, brackets: bool) {
    let width = w.tree.columns(layout).len();
    if width == 0 {
        return;
    }
    if brackets {
        w.char('[');
    }
    for (index, row) in w.tree.rows(id).enumerate() {
        if index > 0 {
            w.char(';');
            w.ask_space();
        }
        for (column, cell) in row.cells.enumerate() {
            if column > 0 {
                if commas {
                    w.char(',');
                }
                w.ask_space();
            }
            w.node(cell);
        }
        if let Some(label) = row
            .label
            .filter(|&label| !w.tree.shows_nothing(label, w.texts))
        {
            w.ask_space();
            w.node(label);
        }
    }
    if brackets {
        w.cancel_space();
        w.char(']');
    }
}
