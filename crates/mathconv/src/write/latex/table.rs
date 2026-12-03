//! Tables: `Table` nodes.

use super::Latex;
use crate::tree::{NodeId, TableRole};
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn table(w: &mut Writer<'_, Latex>, id: NodeId, _role: TableRole, _layout: u32) {
    w.children(id);
}
