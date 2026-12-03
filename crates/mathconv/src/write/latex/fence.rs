//! Fences: `Fence` nodes.

use super::Latex;
use crate::tree::NodeId;
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn fence(w: &mut Writer<'_, Latex>, id: NodeId, _stretchy: bool) {
    w.children(id);
}
