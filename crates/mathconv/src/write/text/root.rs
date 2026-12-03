//! Roots: `Root` nodes.

use super::Text;
use crate::tree::NodeId;
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn root(w: &mut Writer<'_, Text>, id: NodeId) {
    w.children(id);
}
