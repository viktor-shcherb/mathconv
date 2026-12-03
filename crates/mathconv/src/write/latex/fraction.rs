//! Fractions: `Fraction` nodes.

use super::Latex;
use crate::tree::{FractionLine, NodeId};
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn fraction(w: &mut Writer<'_, Latex>, id: NodeId, _line: FractionLine) {
    w.children(id);
}
