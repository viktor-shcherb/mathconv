//! Roots: `Root` nodes.

use super::Latex;
use crate::tree::NodeId;
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn root(w: &mut Writer<'_, Latex>, id: NodeId) {
    w.children(id);
}
