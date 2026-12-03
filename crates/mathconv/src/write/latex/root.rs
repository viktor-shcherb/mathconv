//! Roots: `Root` nodes.

use super::{Latex, square_argument};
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
        square_argument(w, index);
    }
    w.open_group();
    if let Some(radicand) = radicand {
        w.node(radicand);
    }
    w.close_group();
}
