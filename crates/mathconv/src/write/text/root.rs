//! Roots: `Root` nodes.

use super::{Text, open_call};
use crate::tree::NodeId;
use crate::write::Writer;

/// Writes a root as `sqrt(radicand)`, or as `root(index, radicand)` when
/// it has an index.
pub(super) fn root(w: &mut Writer<'_, Text>, id: NodeId) {
    let mut children = w.tree.children(id);
    let radicand = children.next();
    let index = children.next().filter(|&index| !w.tree.is_empty(index));
    if let Some(index) = index {
        open_call(w, "root");
        w.in_script(|w| w.node(index));
        w.char(',');
        w.ask_space();
    } else {
        open_call(w, "sqrt");
    }
    if let Some(radicand) = radicand {
        w.node(radicand);
    }
    w.close_delimiter(')');
}
