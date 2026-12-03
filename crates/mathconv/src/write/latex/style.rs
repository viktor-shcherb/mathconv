//! Enclosures and phantoms: `Enclosure` and `Phantom` nodes.

use super::Latex;
use crate::tree::{Dimensions, Layer, NodeId, Notations, TextRef};
use crate::write::Writer;

/// Writes the content inside the commands of its notations, the first
/// outermost. A notation without a command is left out and recorded.
pub(super) fn enclosure(
    w: &mut Writer<'_, Latex>,
    id: NodeId,
    notations: Notations,
    names: TextRef,
) {
    w.record_undrawn(names);
    nest(w, id, &notations.layers());
}

fn nest(w: &mut Writer<'_, Latex>, id: NodeId, remaining: &[Option<Layer>]) {
    let Some((first, rest)) = remaining.split_first() else {
        w.children(id);
        return;
    };
    let Some(layer) = first else {
        nest(w, id, rest);
        return;
    };
    w.command(match layer {
        Layer::Box => "\\boxed",
        Layer::UpStrike => "\\cancel",
        Layer::DownStrike => "\\bcancel",
        Layer::CrossStrike => "\\xcancel",
        Layer::Top => "\\overline",
        Layer::Bottom => "\\underline",
        Layer::Radical => "\\sqrt",
    });
    w.open_group();
    nest(w, id, rest);
    w.close_group();
}

/// Writes phantom content as the command that keeps the dimensions it
/// keeps. Hidden content keeping width and some height or depth is
/// `\phantom`, only width `\hphantom`, only height or depth `\vphantom`;
/// shown content without height and depth is `\smash`. Content that
/// keeps nothing and is hidden is not written; any other shown content
/// is written plainly.
pub(super) fn phantom(w: &mut Writer<'_, Latex>, id: NodeId, shown: bool, kept: Dimensions) {
    let tall = kept.height || kept.depth;
    let command = match (shown, kept.width, tall) {
        (false, true, true) => "\\phantom",
        (false, true, false) => "\\hphantom",
        (false, false, true) => "\\vphantom",
        (true, _, false) => "\\smash",
        _ => {
            if shown {
                w.children(id);
            } else {
                w.hide(id);
            }
            return;
        }
    };
    w.command(command);
    w.open_group();
    w.children(id);
    w.close_group();
}
