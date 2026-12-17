//! Roots: `Root` nodes.

use super::{Text, is_void, open_call};
use crate::tree::NodeId;
use crate::write::Writer;

/// Writes a root as `sqrt(radicand)`, or as `root(index, radicand)` when
/// it has an index that writes something.
pub(super) fn root(w: &mut Writer<'_, Text>, id: NodeId) {
    let mut children = w.tree.children(id);
    let radicand = children.next();
    let index = children.next();
    if let Some(index) = index.filter(|&index| !is_void(w, index)) {
        open_call(w, "root");
        w.in_script(|w| w.node(index));
        w.char(',');
        w.ask_space();
    } else {
        if let Some(index) = index {
            w.hide(index);
        }
        open_call(w, "sqrt");
    }
    if let Some(radicand) = radicand {
        w.node(radicand);
    }
    w.close_delimiter(')');
}
