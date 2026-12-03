//! Enclosures and phantoms: `Enclosure` and `Phantom` nodes.

use super::Latex;
use crate::tree::{Dimensions, NodeId, Notations};
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn enclosure(w: &mut Writer<'_, Latex>, id: NodeId, _notations: Notations) {
    w.children(id);
}

/// Writes the children as a row.
pub(super) fn phantom(w: &mut Writer<'_, Latex>, id: NodeId, _shown: bool, _kept: Dimensions) {
    w.children(id);
}
