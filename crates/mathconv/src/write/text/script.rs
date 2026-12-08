//! Scripts: `Script` nodes. The helpers [`base`] and [`scripts`] write
//! one base with one subscript and one superscript, as limits do.

use super::Text;
use crate::tree::{Kind, NodeId, TextRef, Token};
use crate::write::Writer;
use crate::write::under_over::{self, Shape};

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
            parts(w, sub, sup, false);
            w.ask_space();
        }
    }
    base(w, base_id);
    let followed = w
        .neighbours(id)
        .1
        .is_some_and(|next| starts_with_letter_or_digit(w, next));
    let mut right = tree.children(id).skip(1);
    for index in 0..right_pairs {
        let (Some(sub), Some(sup)) = (right.next(), right.next()) else {
            break;
        };
        scripts(w, sub, sup, followed && index + 1 == right_pairs);
    }
}

/// Writes the base of a script: as it is when it is simple, a token, a
/// word of text or a fence, and in parentheses otherwise. An empty base
/// is not written.
pub(super) fn base(w: &mut Writer<'_, Text>, id: NodeId) {
    let id = w.sole(id);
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
/// last item asked for comes after the scripts. When `followed`, a letter
/// or a digit comes directly after them, so a last script that is a
/// token or text is put in parentheses, unless that space separates them.
pub(super) fn scripts(w: &mut Writer<'_, Text>, sub: NodeId, sup: NodeId, followed: bool) {
    let space = w.take_space();
    parts(w, sub, sup, followed && !space);
    if space {
        w.ask_space();
    }
}

/// The text of node `id` when it is exactly the ring operator or the
/// degree sign, the superscript that is written as `°`.
fn degree(w: &Writer<'_, Text>, id: NodeId) -> Option<TextRef> {
    match w.tree.kind(id) {
        Kind::Token(Token { text, .. }) | Kind::Text { text, .. }
            if matches!(w.texts.get(text), "\u{2218}" | "\u{b0}") =>
        {
            Some(text)
        }
        _ => None,
    }
}

/// Writes the two scripts of a pair; `followed` says that the last one
/// is followed directly by a letter or a digit. A superscript that is
/// the ring operator or the degree sign, with no subscript, is written
/// as `°` directly after what came before.
fn parts(w: &mut Writer<'_, Text>, sub: NodeId, sup: NodeId, followed: bool) {
    if w.is_blank(sub)
        && let Some(text) = degree(w, sup)
    {
        w.char('\u{b0}');
        w.ledger.written(text, 0);
        return;
    }
    if !w.is_blank(sub) {
        part(w, '_', sub, followed && w.is_blank(sup));
    }
    if w.is_primes(sup) {
        w.in_script(|w| w.node(sup));
    } else if !w.is_blank(sup) {
        part(w, '^', sup, followed);
    }
}

/// Writes a script after its marker, in parentheses unless it is simple.
/// A token or text that `followed` directly by a letter or a digit is in
/// parentheses too.
fn part(w: &mut Writer<'_, Text>, marker: char, id: NodeId, followed: bool) {
    w.char(marker);
    let ends_open = matches!(w.tree.kind(id), Kind::Token(_) | Kind::Text { .. });
    w.in_script(|w| {
        if is_simple(w, id) && !(followed && ends_open) {
            w.node(id);
        } else {
            parenthesised(w, id);
        }
    });
}

/// Whether node `id` is written starting with a letter or a digit.
pub(super) fn starts_with_letter_or_digit(w: &Writer<'_, Text>, id: NodeId) -> bool {
    match w.tree.kind(id) {
        Kind::Token(Token { text, .. }) | Kind::Text { text, .. } => w
            .texts
            .get(text)
            .chars()
            .next()
            .is_some_and(char::is_alphanumeric),
        Kind::Script { left_pairs: 0, .. } | Kind::Row | Kind::Unknown | Kind::Style(_) => w
            .tree
            .children(id)
            .next()
            .is_some_and(|first| starts_with_letter_or_digit(w, first)),
        _ => false,
    }
}

fn parenthesised(w: &mut Writer<'_, Text>, id: NodeId) {
    w.char('(');
    w.node(id);
    w.take_space();
    w.char(')');
}

/// Whether node `id` is a single token, a fence, a name applied to
/// arguments, or text of one word.
fn is_simple(w: &Writer<'_, Text>, id: NodeId) -> bool {
    match w.tree.kind(id) {
        Kind::Token(_) | Kind::Fence { .. } => true,
        Kind::Text { text, .. } => !w.texts.get(text).contains(char::is_whitespace),
        Kind::UnderOver(_) => under_over::shape(w, id) == Shape::Call,
        _ => false,
    }
}
