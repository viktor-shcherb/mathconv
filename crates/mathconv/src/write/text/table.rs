//! Tables: `Table` nodes.

use super::Text;
use crate::tree::{NodeId, TableRole};
use crate::write::Writer;

/// Writes a matrix in square brackets, cells separated by `, ` and rows
/// by `; `. The rows of a table of equations are separated by `; ` and
/// the cells of a row by a space.
pub(super) fn table(w: &mut Writer<'_, Text>, id: NodeId, role: TableRole, layout: u32) {
    let width = w.tree.columns(layout).len();
    if width == 0 {
        return;
    }
    let matrix = role == TableRole::Matrix;
    if matrix {
        w.char('[');
    }
    for (index, cell) in w.tree.children(id).enumerate() {
        if index > 0 {
            if index % width == 0 {
                w.char(';');
            } else if matrix {
                w.char(',');
            }
            w.ask_space();
        }
        w.node(cell);
    }
    if matrix {
        w.cancel_space();
        w.char(']');
    }
}
