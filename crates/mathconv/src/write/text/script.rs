//! Scripts: `Script` nodes.

use super::Text;
use crate::tree::NodeId;
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn script(w: &mut Writer<'_, Text>, id: NodeId, _right_pairs: u32, _left_pairs: u32) {
    w.children(id);
}
