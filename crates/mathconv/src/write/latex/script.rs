//! Scripts: `Script` nodes.

use super::Latex;
use crate::tree::NodeId;
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn script(w: &mut Writer<'_, Latex>, id: NodeId, _right_pairs: u32, _left_pairs: u32) {
    w.children(id);
}
