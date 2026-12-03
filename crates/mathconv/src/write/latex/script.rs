//! Scripts: `Script` nodes. The helpers [`base`] and [`scripts`] write
//! one base with one subscript and one superscript, as limits do.

use super::{Latex, variant_command};
use crate::tree::{Kind, NodeId, Token};
use crate::write::Writer;

/// Writes a script node: the left pairs, then the base, then the right
/// pairs. Each pair of left scripts follows an empty group, and the base
/// follows them. A right pair after the first written one also follows
/// an empty group, so that it does not join the scripts before it.
pub(super) fn script(w: &mut Writer<'_, Latex>, id: NodeId, right_pairs: u32, left_pairs: u32) {
    let tree = w.tree;
    let Some(base_id) = tree.children(id).next() else {
        return;
    };
    let right = usize::try_from(right_pairs).unwrap_or(usize::MAX);
    let left_parts = tree
        .children(id)
        .skip(right.saturating_mul(2).saturating_add(1));
    pairs(w, left_parts, left_pairs, true);
    base(w, base_id);
    pairs(w, tree.children(id).skip(1), right_pairs, false);
}

/// Writes `count` pairs of scripts, each pair after an empty group
/// except, when `group_first` is false, the first one written.
fn pairs(
    w: &mut Writer<'_, Latex>,
    mut parts: impl Iterator<Item = NodeId>,
    count: u32,
    group_first: bool,
) {
    let mut grouped = group_first;
    for _ in 0..count {
        let (Some(sub), Some(sup)) = (parts.next(), parts.next()) else {
            return;
        };
        if w.is_blank(sub) && w.is_blank(sup) {
            continue;
        }
        if grouped {
            w.command("{}");
        }
        scripts(w, sub, sup);
        grouped = true;
    }
}

/// Writes the base of a script: as it is when it is one token, one text
/// or a fence, and in braces otherwise. An empty base is an empty group,
/// so that the scripts do not attach to the item before it.
pub(super) fn base(w: &mut Writer<'_, Latex>, id: NodeId) {
    if w.is_blank(id) {
        w.command("{}");
    } else if matches!(
        w.tree.kind(id),
        Kind::Token(_) | Kind::Text { .. } | Kind::Fence { .. }
    ) {
        w.node(id);
    } else {
        w.open_group();
        w.node(id);
        w.close_group();
    }
}

/// Writes the subscript and the superscript that attach to what was
/// written before, the subscript first. An empty script is left out. A
/// superscript of primes is written as apostrophes. The space that the
/// last item asked for comes after the scripts.
pub(super) fn scripts(w: &mut Writer<'_, Latex>, sub: NodeId, sup: NodeId) {
    let space = w.take_space();
    if !w.is_blank(sub) {
        part(w, '_', sub);
    }
    if w.is_primes(sup) {
        w.in_script(|w| w.node(sup));
    } else if !w.is_blank(sup) {
        part(w, '^', sup);
    }
    if space {
        w.ask_space();
    }
}

/// Writes a script after its marker: bare when it is one Latin letter or
/// one digit, in braces otherwise.
fn part(w: &mut Writer<'_, Latex>, marker: char, id: NodeId) {
    w.char(marker);
    w.in_script(|w| {
        if is_letter_or_digit(w, id) {
            w.node(id);
        } else {
            w.open_group();
            w.node(id);
            w.close_group();
        }
    });
}

/// Whether node `id` is written as exactly one Latin letter or digit.
fn is_letter_or_digit(w: &Writer<'_, Latex>, id: NodeId) -> bool {
    let Kind::Token(Token { text, variant, .. }) = w.tree.kind(id) else {
        return false;
    };
    let text = w.texts.get(text);
    let mut characters = text.chars();
    matches!((characters.next(), characters.next()), (Some(c), None) if c.is_ascii_alphanumeric())
        && variant_command(variant, text).is_none()
}
