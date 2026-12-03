//! Items set below and above a base: `UnderOver` nodes.

use super::Latex;
use crate::tree::{NodeId, UnderOver};
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn under_over(w: &mut Writer<'_, Latex>, id: NodeId, _under_over: UnderOver) {
    w.children(id);
}
