//! Enclosures and phantoms: `Enclosure` and `Phantom` nodes.

use super::Text;
use crate::tree::{Dimensions, Layer, NodeId, Notations, TextRef};
use crate::write::Writer;

/// Writes the content inside the names of its notations, the first
/// outermost. A notation without a name is left out and recorded.
pub(super) fn enclosure(
    w: &mut Writer<'_, Text>,
    id: NodeId,
    notations: Notations,
    names: TextRef,
) {
    w.record_undrawn(names);
    nest(w, id, &notations.layers());
}

fn nest(w: &mut Writer<'_, Text>, id: NodeId, remaining: &[Option<Layer>]) {
    let Some((first, rest)) = remaining.split_first() else {
        w.children(id);
        return;
    };
    let Some(layer) = first else {
        nest(w, id, rest);
        return;
    };
    // A name that follows a letter or digit needs a space before it.
    if w.last_char().is_some_and(char::is_alphanumeric) {
        w.ask_space();
    }
    let name = match layer {
        Layer::Box => "box",
        Layer::UpStrike | Layer::DownStrike | Layer::CrossStrike => "cancel",
        Layer::Top => "overline",
        Layer::Bottom => "underline",
        Layer::Radical => "sqrt",
    };
    for character in name.chars() {
        w.char(character);
    }
    w.char_in_place('(');
    nest(w, id, rest);
    w.char_in_place(')');
}

/// Hidden content is not written; shown content is.
pub(super) fn phantom(w: &mut Writer<'_, Text>, id: NodeId, shown: bool, _kept: Dimensions) {
    if shown {
        w.children(id);
    } else {
        w.hide(id);
    }
}
