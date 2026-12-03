//! Fractions: `Fraction` nodes.

use super::Text;
use crate::tree::{FractionLine, NodeId};
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn fraction(w: &mut Writer<'_, Text>, id: NodeId, _line: FractionLine) {
    w.children(id);
}
