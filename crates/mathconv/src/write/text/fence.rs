//! Fences: `Fence` nodes.

use super::Text;
use crate::tree::{Form, NodeId};
use crate::write::Writer;

/// Writes the opening delimiter, the content and the closing delimiter.
pub(super) fn fence(w: &mut Writer<'_, Text>, id: NodeId, _stretchy: bool) {
    let Some(parts) = w.tree.fence_parts(id) else {
        w.children(id);
        return;
    };
    w.delimiter(parts.open, Form::Prefix);
    w.node(parts.content);
    w.delimiter(parts.close, Form::Postfix);
}
