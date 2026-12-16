//! Items set below and above a base: `UnderOver` nodes.

use super::{Text, is_void, open_call, script};
use crate::tables;
use crate::tree::{Class, Kind, NodeId, Token, UnderOver};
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
    if marked_letter(w, id) {
        return;
    }
    let after = script::After::of(w, id);
    match under_over::shape(w, id) {
        Shape::Limits(_) => {
            script::base(w, items.base, |_| false);
            script::scripts(w, items.below, items.above, after);
        }
        Shape::Label => {
            w.node(items.base);
            script::scripts(w, items.below, items.above, after);
        }
        Shape::Call => call(w, items, flags),
    }
}

/// The accent token of `UnderOver` node `id` when it sets one combining
/// accent over or under a character, as the text reader reads a
/// character followed by the mark: the base a token of one character,
/// with marks of its own, or such a node, and nothing on the other side.
fn combining_mark(w: &Writer<'_, Text>, id: NodeId) -> Option<(NodeId, Token)> {
    let Kind::UnderOver(flags) = w.tree.kind(id) else {
        return None;
    };
    let items = under_over::items(w, id)?;
    let (mark, other) = match (flags.accent_above, flags.accent_below) {
        (true, false) => (items.above, items.below),
        (false, true) => (items.below, items.above),
        _ => return None,
    };
    let accent = under_over::mark(w, mark)?;
    if !is_void(w, other)
        || !tables::is_combining_accent(accent)
        || tables::is_accent_below(accent) != flags.accent_below
    {
        return None;
    }
    let Kind::Token(token) = w.tree.kind(mark) else {
        return None;
    };
    let base = w.sole(items.base);
    let simple = match w.tree.kind(base) {
        Kind::Token(letter) => {
            let mut characters = w.texts.get(letter.text).chars();
            letter.class != Class::FunctionName
                && characters
                    .next()
                    .is_some_and(|first| !first.is_whitespace())
                && characters.all(tables::is_combining)
        }
        _ => combining_mark(w, base).is_some(),
    };
    simple.then_some((mark, token))
}

/// Writes a character with the combining accents set over or under it,
/// as [`combining_mark`] finds them: the character, then the marks.
/// Returns whether it did.
fn marked_letter(w: &mut Writer<'_, Text>, id: NodeId) -> bool {
    let Some((mark, token)) = combining_mark(w, id) else {
        return false;
    };
    let base = under_over::items(w, id).map(|items| w.sole(items.base));
    match base.map(|base| (base, w.tree.kind(base))) {
        Some((_, Kind::Token(letter))) => {
            for (offset, character) in w.texts.get(letter.text).char_indices() {
                if offset == 0 {
                    w.char(super::styled(character, letter.variant));
                } else {
                    w.char_in_place(character);
                }
                w.ledger.written(letter.text, offset);
            }
        }
        Some((base, _)) => {
            marked_letter(w, base);
        }
        None => return false,
    }
    let Some(accent) = under_over::mark(w, mark) else {
        return true;
    };
    w.char_in_place(accent);
    w.ledger.written(token.text, 0);
    true
}

/// Writes the base inside the names of the items set below and above it,
/// the one below outermost. An item with no name of its own is the second
/// argument of `under`, `over` or, with both items, `underover`.
fn call(w: &mut Writer<'_, Text>, items: Items, flags: UnderOver) {
    let below = !is_void(w, items.below);
    let above = !is_void(w, items.above);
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
