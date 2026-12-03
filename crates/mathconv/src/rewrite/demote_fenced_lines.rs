//! Makes a matrix of a column of left-aligned lines of equations that is
//! the whole content of a fence. Authors set such lines in a one-column
//! `array` inside the brackets; `aligned` would put an empty left-hand
//! side, a `&` at the start of each line, inside them.

use super::{Action, Context, Mark, Reach, Rule};
use crate::tree::{Align, Kind, NodeId, TableRole, Texts, Tree};

pub const RULE: Rule = Rule {
    name: "demote-fenced-lines",
    reach: Reach::Row,
    changes,
    visit,
};

fn changes(tree: &Tree, id: NodeId, kind: Kind, _: Texts) -> bool {
    matches!(kind, Kind::Fence { .. }) && fenced_lines(tree, id).is_some()
}

/// The table that is the whole content of the fence `id`, when it holds
/// one column of left-aligned lines of equations.
fn fenced_lines(tree: &Tree, id: NodeId) -> Option<NodeId> {
    let parts = tree.fence_parts(id)?;
    let table = tree.whole_content(parts.content)?;
    match tree.kind(table) {
        Kind::Table {
            role: TableRole::Equations,
            layout,
        } if matches!(tree.columns(layout), [column] if column.align == Align::Left) => Some(table),
        _ => None,
    }
}

fn visit(tree: &Tree, id: NodeId, kind: Kind, context: &mut Context) -> Action {
    match kind {
        Kind::Fence { .. } => {
            if let Some(table) = fenced_lines(tree, id) {
                let size = usize::try_from(tree.next_id()).unwrap_or(0);
                if context.marks.len() < size {
                    context.marks.resize(size, Mark::None);
                }
                if let Some(slot) = usize::try_from(table)
                    .ok()
                    .and_then(|index| context.marks.get_mut(index))
                {
                    *slot = Mark::Fenced;
                }
            }
            Action::Keep
        }
        Kind::Table {
            role: TableRole::Equations,
            layout,
        } if usize::try_from(id)
            .ok()
            .and_then(|index| context.marks.get(index))
            .is_some_and(|&mark| mark == Mark::Fenced) =>
        {
            Action::Replace(Kind::Table {
                role: TableRole::Matrix,
                layout,
            })
        }
        _ => Action::Keep,
    }
}
