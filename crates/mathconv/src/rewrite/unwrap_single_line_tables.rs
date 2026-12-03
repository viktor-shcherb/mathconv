//! Unwraps tables that hold one line: a table of one cell is its cell,
//! and a table of equations with one row is the cells of that row one
//! after another. Such a table only wraps a display equation, or splits
//! one equation at its relation sign.

use super::{Action, Context, Rule};
use crate::tree::{Kind, NodeId, TableRole, Tree};

pub const RULE: Rule = Rule {
    name: "unwrap-single-line-tables",
    applies,
    visit,
};

fn applies(tree: &Tree, _context: &Context) -> bool {
    tree.has_tables() && tree.ids().any(|id| replacement(tree, id).is_some())
}

fn visit(tree: &Tree, id: NodeId, _context: &mut Context) -> Action {
    replacement(tree, id).unwrap_or(Action::Keep)
}

/// What replaces node `id`, when it is a table of one line.
fn replacement(tree: &Tree, id: NodeId) -> Option<Action> {
    let Kind::Table { role, layout } = tree.kind(id) else {
        return None;
    };
    let width = tree.columns(layout).len();
    let cells = tree.children(id).take(width.saturating_add(1)).count();
    if cells == 1 {
        Some(Action::Unwrap)
    } else if role == TableRole::Equations && width > 0 && cells == width {
        Some(Action::Replace(Kind::Row))
    } else {
        None
    }
}
