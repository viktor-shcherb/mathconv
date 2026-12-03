//! Items set below and above a base: `UnderOver` nodes.

use super::{Text, open_call, script};
use crate::tree::{NodeId, UnderOver};
use crate::write::Writer;
use crate::write::under_over::{self, Accent, Items, Shape};

/// Writes a base with limits as scripts, a brace with its label as a
/// script, and anything else as a name applied to the base and the items
/// set below and above it.
pub(super) fn under_over(w: &mut Writer<'_, Text>, id: NodeId, flags: UnderOver) {
    let Some(items) = under_over::items(w, id) else {
        w.children(id);
        return;
    };
    let followed = w
        .neighbours(id)
        .1
        .is_some_and(|next| script::starts_with_letter_or_digit(w, next));
    match under_over::shape(w, id, flags) {
        Shape::Limits(_) => {
            script::base(w, items.base);
            script::scripts(w, items.below, items.above, followed);
        }
        Shape::Label => {
            w.node(items.base);
            script::scripts(w, items.below, items.above, followed);
        }
        Shape::Call => call(w, items, flags),
    }
}

/// Writes the base inside the names of the items set below and above it,
/// the one below outermost. An item with no name of its own is the second
/// argument of `under`, `over` or, with both items, `underover`.
fn call(w: &mut Writer<'_, Text>, items: Items, flags: UnderOver) {
    let below = !w.is_blank(items.below);
    let above = !w.is_blank(items.above);
    let below_name = below
        .then(|| name(w, items.below, flags.accent_below, true))
        .flatten();
    let above_name = above
        .then(|| name(w, items.above, flags.accent_above, false))
        .flatten();
    if below && above && below_name.is_none() && above_name.is_none() {
        open_call(w, "underover");
        w.node(items.base);
        argument(w, items.below);
        argument(w, items.above);
        w.close_delimiter(')');
        return;
    }
    if below {
        open(w, items.below, below_name, "under");
    }
    if above {
        open(w, items.above, above_name, "over");
    }
    w.node(items.base);
    if above {
        close(w, items.above, above_name);
    }
    if below {
        close(w, items.below, below_name);
    }
}

/// The name that item `id` has, set above or below a base: that of the
/// accent or the brace it draws.
fn name(w: &Writer<'_, Text>, id: NodeId, flagged: bool, below: bool) -> Option<&'static str> {
    if under_over::is_brace(w, id) {
        return Some(if below { "underbrace" } else { "overbrace" });
    }
    let accent = under_over::accent(w, id, flagged, below)?;
    match (accent, below) {
        (Accent::Bar, true) => Some("underline"),
        (_, true)
        | (Accent::Left | Accent::Both | Accent::Dddot | Accent::Ddddot | Accent::Ring, _) => None,
        (Accent::Hat, _) => Some("hat"),
        (Accent::Tilde, _) => Some("tilde"),
        (Accent::Bar, _) => Some("bar"),
        (Accent::Right, _) => Some("vec"),
        (Accent::Dot, _) => Some("dot"),
        (Accent::Ddot, _) => Some("ddot"),
        (Accent::Check, _) => Some("check"),
        (Accent::Breve, _) => Some("breve"),
        (Accent::Acute, _) => Some("acute"),
        (Accent::Grave, _) => Some("grave"),
    }
}

/// Opens the call of an item, which is `name` when it has one and
/// `fallback` otherwise.
fn open(w: &mut Writer<'_, Text>, item: NodeId, name: Option<&str>, fallback: &str) {
    if let Some(name) = name {
        w.account(item);
        open_call(w, name);
    } else {
        open_call(w, fallback);
    }
}

/// Closes the call of an item: a call without a name of its own ends
/// with the item as its second argument.
fn close(w: &mut Writer<'_, Text>, item: NodeId, name: Option<&str>) {
    if name.is_none() {
        argument(w, item);
    }
    w.close_delimiter(')');
}

/// Writes an item as a further argument of a call.
fn argument(w: &mut Writer<'_, Text>, id: NodeId) {
    w.no_space();
    w.char(',');
    w.ask_space();
    w.node(id);
}
