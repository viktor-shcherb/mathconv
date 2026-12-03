//! Tables: `Table` nodes.

use super::Text;
use crate::tree::{NodeId, TableRole};
use crate::write::Writer;

/// Writes the children as a row.
pub(super) fn table(w: &mut Writer<'_, Text>, id: NodeId, _role: TableRole, _layout: u32) {
    w.children(id);
}
