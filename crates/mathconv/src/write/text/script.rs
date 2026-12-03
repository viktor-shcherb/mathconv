//! Scripts: `Script` nodes. The helpers [`base`] and [`scripts`] write
//! one base with one subscript and one superscript, as limits do.

use super::Text;
use crate::tree::{Kind, NodeId};
use crate::write::Writer;

/// Writes a script node: the left pairs, a space, the base, then the
/// right pairs.
pub(super) fn script(w: &mut Writer<'_, Text>, id: NodeId, right_pairs: u32, left_pairs: u32) {
    let tree = w.tree;
    let Some(base_id) = tree.children(id).next() else {
        return;
    };
    let right = usize::try_from(right_pairs).unwrap_or(usize::MAX);
    let mut left = tree
        .children(id)
        .skip(right.saturating_mul(2).saturating_add(1));
    for _ in 0..left_pairs {
        let (Some(sub), Some(sup)) = (left.next(), left.next()) else {
            break;
        };
        if !(w.is_blank(sub) && w.is_blank(sup)) {
            w.ask_space();
            parts(w, sub, sup);
            w.ask_space();
        }
    }
    base(w, base_id);
    let mut right = tree.children(id).skip(1);
    for _ in 0..right_pairs {
        let (Some(sub), Some(sup)) = (right.next(), right.next()) else {
            break;
        };
        scripts(w, sub, sup);
    }
}

/// Writes the base of a script: as it is when it is simple, a token, a
/// word of text or a fence, and in parentheses otherwise. An empty base
/// is not written.
pub(super) fn base(w: &mut Writer<'_, Text>, id: NodeId) {
    if w.is_blank(id) {
        return;
    }
    if is_simple(w, id) {
        w.node(id);
    } else {
        parenthesised(w, id);
    }
}

/// Writes the subscript and the superscript that attach to what was
/// written before, the subscript first. An empty script is left out. A
/// superscript of primes is written as apostrophes. The space that the
/// last item asked for comes after the scripts.
pub(super) fn scripts(w: &mut Writer<'_, Text>, sub: NodeId, sup: NodeId) {
    let space = w.take_space();
    parts(w, sub, sup);
    if space {
        w.ask_space();
    }
}

/// Writes the two scripts of a pair.
fn parts(w: &mut Writer<'_, Text>, sub: NodeId, sup: NodeId) {
    if !w.is_blank(sub) {
        part(w, '_', sub);
    }
    if w.is_primes(sup) {
        w.in_script(|w| w.node(sup));
    } else if !w.is_blank(sup) {
        part(w, '^', sup);
    }
}

/// Writes a script after its marker, in parentheses unless it is simple.
fn part(w: &mut Writer<'_, Text>, marker: char, id: NodeId) {
    w.char(marker);
    w.in_script(|w| {
        if is_simple(w, id) {
            w.node(id);
        } else {
            parenthesised(w, id);
        }
    });
}

fn parenthesised(w: &mut Writer<'_, Text>, id: NodeId) {
    w.char('(');
    w.node(id);
    w.take_space();
    w.char(')');
}

/// Whether node `id` is a single token, a fence, or text of one word.
fn is_simple(w: &Writer<'_, Text>, id: NodeId) -> bool {
    match w.tree.kind(id) {
        Kind::Token(_) | Kind::Fence { .. } => true,
        Kind::Text { text, .. } => !w.texts.get(text).contains(char::is_whitespace),
        _ => false,
    }
}
