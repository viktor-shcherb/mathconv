//! Roots: `Root` nodes.

use super::Latex;
use crate::tree::NodeId;
use crate::write::Writer;

/// Writes a root as `\sqrt`, with its index, when it has one, in square
/// brackets.
pub(super) fn root(w: &mut Writer<'_, Latex>, id: NodeId) {
    let mut children = w.tree.children(id);
    let radicand = children.next();
    let index = children.next().filter(|&index| !w.tree.is_empty(index));
    w.command("\\sqrt");
    if let Some(index) = index {
        w.open_delimiter('[');
        let start = w.out.len();
        w.in_script(|w| w.node(index));
        // A `]` inside the index would end it early: group it.
        if w.out
            .get(start..)
            .is_some_and(|written| written.contains(']'))
        {
            w.out.insert(start, '{');
            w.close_group();
        }
        w.close_delimiter(']');
    }
    w.open_group();
    if let Some(radicand) = radicand {
        w.node(radicand);
    }
    w.close_group();
}
